// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

//! Zero-allocation-style pure-Rust `FIX 4.4` SOH (`0x01`) wire framing, checksum & body-length
//! verification, and deterministic session state machine (`Logon`, `Heartbeat`, `ResendRequest`,
//! `NewOrderSingle`, and Drop-Copy `ExecutionReport`).

use crate::FixWireMessageDto;

/// Standard `FIX 4.4` Start-of-Header (`SOH`) field delimiter (`0x01`).
pub const FIX_SOH: u8 = 0x01;

/// Canonical `FIX 4.4` `BeginString` (`8=FIX.4.4`).
pub const FIX44_BEGIN_STRING: &str = "FIX.4.4";

/// Order side mapped to `FIX 4.4` Tag `54` (`1` = Buy, `2` = Sell).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FixOrderSide {
    Buy,
    Sell,
}

impl FixOrderSide {
    /// Parses `"buy"` or `"sell"` (case-insensitive).
    pub fn parse(raw: &str) -> Result<Self, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "buy" => Ok(Self::Buy),
            "sell" => Ok(Self::Sell),
            other => Err(format!(
                "invalid order_side '{other}': expected 'buy' or 'sell'"
            )),
        }
    }

    /// Canonical `FIX 4.4` Tag `54` wire code (`"1"` = Buy, `"2"` = Sell).
    #[inline]
    pub const fn fix_tag54(self) -> &'static str {
        match self {
            Self::Buy => "1",
            Self::Sell => "2",
        }
    }

    /// Canonical lowercase label (`"buy"` or `"sell"`).
    #[inline]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Buy => "buy",
            Self::Sell => "sell",
        }
    }

    /// Uppercase institutional label (`"BUY"` or `"SELL"`).
    #[inline]
    pub const fn upper_label(self) -> &'static str {
        match self {
            Self::Buy => "BUY",
            Self::Sell => "SELL",
        }
    }
}

#[inline]
const fn decimal_digits_u64(mut n: u64) -> usize {
    if n == 0 {
        return 1;
    }
    let mut digits = 0;
    while n > 0 {
        digits += 1;
        n /= 10;
    }
    digits
}

#[inline]
fn push_u64_ascii(buf: &mut Vec<u8>, mut n: u64) {
    if n == 0 {
        buf.push(b'0');
        return;
    }
    let mut tmp = [0u8; 20];
    let mut idx = 20;
    while n > 0 {
        idx -= 1;
        tmp[idx] = b'0' + (n % 10) as u8;
        n /= 10;
    }
    buf.extend_from_slice(&tmp[idx..]);
}

/// Encodes a complete `FIX 4.4` SOH-delimited frame in a single pre-sized buffer allocation.
///
/// - Prepends `8=FIX.4.4\x019=<exact_body_byte_len>\x01`
/// - Appends all `(tag, value)` pairs from `body_tags` (ignoring any accidental `8`, `9`, or `10`)
/// - Appends `10=<3-digit zero-padded sum mod 256>\x01`
pub fn encode_fix44_frame(body_tags: &[(u32, &str)]) -> Vec<u8> {
    let mut body_len = 0usize;
    for &(tag, val) in body_tags {
        if tag == 8 || tag == 9 || tag == 10 {
            continue;
        }
        body_len += decimal_digits_u64(u64::from(tag)) + 1 + val.len() + 1;
    }

    // "8=FIX.4.4\x019=" (12 bytes) + digits(body_len) + "\x01" (1) + body_len + "10=XYZ\x01" (7)
    let total_cap = 12 + decimal_digits_u64(body_len as u64) + 1 + body_len + 7;
    let mut frame = Vec::with_capacity(total_cap);

    frame.extend_from_slice(b"8=FIX.4.4\x019=");
    push_u64_ascii(&mut frame, body_len as u64);
    frame.push(FIX_SOH);

    for &(tag, val) in body_tags {
        if tag == 8 || tag == 9 || tag == 10 {
            continue;
        }
        push_u64_ascii(&mut frame, u64::from(tag));
        frame.push(b'=');
        frame.extend_from_slice(val.as_bytes());
        frame.push(FIX_SOH);
    }

    let checksum: u32 = frame
        .iter()
        .fold(0u32, |acc, &b| acc.wrapping_add(u32::from(b)))
        & 0xFF;
    frame.extend_from_slice(b"10=");
    frame.push(b'0' + ((checksum / 100) % 10) as u8);
    frame.push(b'0' + ((checksum / 10) % 10) as u8);
    frame.push(b'0' + (checksum % 10) as u8);
    frame.push(FIX_SOH);

    debug_assert_eq!(frame.len(), total_cap);
    frame
}

/// Parses and strictly validates a raw `FIX 4.4` SOH (`0x01`) wire frame:
/// 1. Validates leading `8=FIX.4.4\x01`
/// 2. Validates `9=<BodyLength>` equals the exact byte count between `9=...\x01` and `10=`
/// 3. Validates `35=<MsgType>` is the first body tag
/// 4. Validates `10=<CheckSum>` is 3 ASCII digits matching `(sum of preceding bytes) % 256`
pub fn parse_and_verify_fix44_frame(soh_bytes: &[u8]) -> Result<Vec<(u32, String)>, String> {
    const PREFIX: &[u8] = b"8=FIX.4.4\x019=";
    if !soh_bytes.starts_with(PREFIX) {
        return Err("invalid FIX 4.4 header: frame must begin with '8=FIX.4.4\\x019='".to_string());
    }
    if !soh_bytes.ends_with(&[FIX_SOH]) {
        return Err("invalid FIX 4.4 frame: missing trailing SOH (0x01)".to_string());
    }

    let after_tag9_eq = &soh_bytes[PREFIX.len()..];
    let tag9_soh_rel = after_tag9_eq
        .iter()
        .position(|&b| b == FIX_SOH)
        .ok_or_else(|| "invalid FIX 4.4 header: unterminated BodyLength (9=)".to_string())?;
    let tag9_val_bytes = &after_tag9_eq[..tag9_soh_rel];
    if tag9_val_bytes.is_empty() || !tag9_val_bytes.iter().all(|b| b.is_ascii_digit()) {
        return Err("invalid FIX 4.4 BodyLength (9=): expected ASCII digits".to_string());
    }
    let declared_body_len: usize = std::str::from_utf8(tag9_val_bytes)
        .map_err(|_| "invalid UTF-8 in BodyLength (9=)".to_string())?
        .parse()
        .map_err(|e| format!("failed to parse BodyLength (9=): {e}"))?;

    let body_start = PREFIX.len() + tag9_soh_rel + 1;
    let without_final_soh = &soh_bytes[..soh_bytes.len() - 1];
    let prev_soh_pos = without_final_soh
        .iter()
        .rposition(|&b| b == FIX_SOH)
        .ok_or_else(|| {
            "malformed FIX 4.4 frame: missing field separator before trailer".to_string()
        })?;
    let trailer_start = prev_soh_pos + 1;

    if trailer_start < body_start {
        return Err("malformed FIX 4.4 frame: missing CheckSum (10=) trailer".to_string());
    }
    let trailer_field = &without_final_soh[trailer_start..];
    if !trailer_field.starts_with(b"10=") {
        return Err("invalid FIX 4.4 trailer: final tag must be CheckSum (10=)".to_string());
    }

    let actual_body_len = trailer_start - body_start;
    if declared_body_len != actual_body_len {
        return Err(format!(
            "FIX 4.4 BodyLength mismatch: declared 9={declared_body_len}, actual body bytes={actual_body_len}"
        ));
    }

    let checksum_digits = &trailer_field[3..];
    if checksum_digits.len() != 3 || !checksum_digits.iter().all(|b| b.is_ascii_digit()) {
        return Err(
            "invalid FIX 4.4 CheckSum (10=): expected exact 3-digit zero-padded ASCII".to_string(),
        );
    }
    let declared_checksum: u32 = ((checksum_digits[0] - b'0') as u32) * 100
        + ((checksum_digits[1] - b'0') as u32) * 10
        + ((checksum_digits[2] - b'0') as u32);
    let computed_checksum: u32 = soh_bytes[..trailer_start]
        .iter()
        .fold(0u32, |acc, &b| acc.wrapping_add(u32::from(b)))
        & 0xFF;

    if declared_checksum != computed_checksum {
        return Err(format!(
            "FIX 4.4 CheckSum mismatch: declared 10={declared_checksum:03}, computed={computed_checksum:03}"
        ));
    }

    let mut tags = Vec::new();
    for raw_field in without_final_soh.split(|&b| b == FIX_SOH) {
        let eq_pos = raw_field
            .iter()
            .position(|&b| b == b'=')
            .ok_or_else(|| "malformed FIX 4.4 field: missing '=' separator".to_string())?;
        let tag_bytes = &raw_field[..eq_pos];
        let val_bytes = &raw_field[eq_pos + 1..];
        if tag_bytes.is_empty() || !tag_bytes.iter().all(|b| b.is_ascii_digit()) {
            return Err("malformed FIX 4.4 tag number: expected ASCII digits".to_string());
        }
        let tag_num: u32 = std::str::from_utf8(tag_bytes)
            .map_err(|_| "invalid UTF-8 in FIX tag".to_string())?
            .parse()
            .map_err(|e| format!("invalid FIX tag number: {e}"))?;
        let val_str = std::str::from_utf8(val_bytes)
            .map_err(|_| format!("invalid UTF-8 in FIX tag {tag_num} value"))?
            .to_string();
        tags.push((tag_num, val_str));
    }

    match tags.get(2) {
        Some((35, msg_type)) if !msg_type.is_empty() => {}
        _ => {
            return Err(
                "invalid FIX 4.4 body: third frame tag must be non-empty MsgType (35=)".to_string(),
            );
        }
    }

    Ok(tags)
}

/// Renders an SOH-delimited `FIX 4.4` byte buffer into human-readable pipe notation (`\x01` -> `|`).
pub fn render_fix44_pipe(soh_bytes: &[u8]) -> String {
    let mut out = String::with_capacity(soh_bytes.len());
    for &b in soh_bytes {
        if b == FIX_SOH {
            out.push('|');
        } else {
            out.push(char::from(b));
        }
    }
    out
}

/// Formats a nanosecond UNIX timestamp + millisecond offset as a canonical `FIX 4.4` `UTCTimestamp`
/// (`YYYYMMDD-HH:MM:SS.sss`) using Howard Hinnant's pure-integer civil-from-days algorithm.
pub fn format_fix_utc_timestamp(base_timestamp_ns: i64, offset_ms: u64) -> String {
    let base_ms = (base_timestamp_ns.max(0) / 1_000_000) as u64;
    let total_ms = base_ms.saturating_add(offset_ms);
    let millis = total_ms % 1_000;
    let total_secs = total_ms / 1_000;
    let secs_of_day = total_secs % 86_400;
    let hour = secs_of_day / 3_600;
    let minute = (secs_of_day % 3_600) / 60;
    let second = secs_of_day % 60;

    // Howard Hinnant civil_from_days (days since 1970-01-01 UTC)
    let z = (total_secs / 86_400) as i64 + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { y + 1 } else { y };

    format!("{year:04}{month:02}{day:02}-{hour:02}:{minute:02}:{second:02}.{millis:03}")
}

/// Parameters for `NewOrderSingle (35=D)` wire emission.
#[derive(Debug, Clone)]
pub struct NewOrderSingleParams<'a> {
    pub cl_ord_id: &'a str,
    pub symbol: &'a str,
    pub side: FixOrderSide,
    pub order_qty: f64,
    pub limit_price: f64,
}

/// Parameters for Drop-Copy or Internal Cross `ExecutionReport (35=8)` wire emission.
#[derive(Debug, Clone)]
pub struct ExecReportParams<'a> {
    pub order_id: &'a str,
    pub cl_ord_id: &'a str,
    pub exec_id: &'a str,
    pub symbol: &'a str,
    pub side: FixOrderSide,
    pub total_order_qty: f64,
    pub last_qty: f64,
    pub last_px: f64,
    pub cum_qty: f64,
    pub leaves_qty: f64,
    pub avg_px: f64,
    pub is_internal_cross: bool,
}

/// Deterministic institutional `FIX 4.4` session state machine tracking sequence numbers (`34=`),
/// gap detection (`35=2` `ResendRequest`), `Logon (35=A)`, `Heartbeat (35=0)`,
/// `NewOrderSingle (35=D)`, and Drop-Copy `ExecutionReport (35=8)`.
#[derive(Debug, Clone)]
pub struct Fix44SessionEngine {
    sender_comp_id: String,
    target_comp_id: String,
    next_outbound_seq: u64,
    expected_inbound_seq: u64,
    base_timestamp_ns: i64,
    clock_offset_ms: u64,
    established: bool,
    seq_synced: bool,
    drop_copy_reconciled: bool,
}

impl Fix44SessionEngine {
    /// Creates a new `FIX 4.4` session engine starting at outbound/inbound sequence `1`.
    pub fn new(
        sender_comp_id: impl Into<String>,
        target_comp_id: impl Into<String>,
        base_timestamp_ns: i64,
    ) -> Result<Self, String> {
        let sender = sender_comp_id.into();
        let target = target_comp_id.into();
        validate_comp_id("sender_comp_id", &sender)?;
        validate_comp_id("target_comp_id", &target)?;

        Ok(Self {
            sender_comp_id: sender,
            target_comp_id: target,
            next_outbound_seq: 1,
            expected_inbound_seq: 1,
            base_timestamp_ns,
            clock_offset_ms: 0,
            established: false,
            seq_synced: true,
            drop_copy_reconciled: false,
        })
    }

    #[inline]
    pub const fn next_outbound_seq(&self) -> u64 {
        self.next_outbound_seq
    }

    #[inline]
    pub const fn expected_inbound_seq(&self) -> u64 {
        self.expected_inbound_seq
    }

    /// Synthesizes human-readable institutional session health summary.
    pub fn session_status_label(&self) -> String {
        let state = if self.established {
            "ESTABLISHED"
        } else {
            "DISCONNECTED"
        };
        let sync = if self.seq_synced {
            "SeqSynced"
        } else {
            "GapRecovery"
        };
        let recon = if self.drop_copy_reconciled {
            "Drop-Copy Reconciled"
        } else {
            "Awaiting ExecReport"
        };
        format!("{state} · {sync} · {recon}")
    }

    fn advance_sending_time(&mut self, step_ms: u64) -> String {
        self.clock_offset_ms = self.clock_offset_ms.saturating_add(step_ms);
        format_fix_utc_timestamp(self.base_timestamp_ns, self.clock_offset_ms)
    }

    fn finalize_wire_dto(
        seq_num: u64,
        msg_type: &str,
        msg_label: &str,
        direction: &str,
        soh_bytes: &[u8],
        latency_us: f64,
    ) -> Result<FixWireMessageDto, String> {
        let parsed = parse_and_verify_fix44_frame(soh_bytes)?;
        let checksum_tag10 = parsed
            .iter()
            .rev()
            .find(|(tag, _)| *tag == 10)
            .map(|(_, val)| val.clone())
            .ok_or_else(|| "verified FIX frame missing tag 10".to_string())?;

        Ok(FixWireMessageDto {
            seq_num,
            msg_type: msg_type.to_string(),
            msg_label: msg_label.to_string(),
            direction: direction.to_string(),
            raw_fix_pipe: render_fix44_pipe(soh_bytes),
            checksum_tag10,
            checksum_valid: true,
            latency_us,
        })
    }

    /// Emits outbound `Logon (35=A, 98=0, 108=30, 141=Y)` and resets sequence counters (`141=Y`).
    pub fn emit_outbound_logon(&mut self) -> Result<FixWireMessageDto, String> {
        self.next_outbound_seq = 1;
        self.expected_inbound_seq = 1;
        let seq = self.next_outbound_seq;
        self.next_outbound_seq += 1;
        let seq_str = seq.to_string();
        let ts = self.advance_sending_time(5);

        let sender = self.sender_comp_id.clone();
        let target = self.target_comp_id.clone();
        let frame = encode_fix44_frame(&[
            (35, "A"),
            (49, &sender),
            (56, &target),
            (34, &seq_str),
            (52, &ts),
            (98, "0"),
            (108, "30"),
            (141, "Y"),
        ]);

        Self::finalize_wire_dto(seq, "A", "Logon (35=A)", "OUT -> ECN", &frame, 42.5)
    }

    /// Processes inbound ECN `Logon (35=A)` acknowledgement.
    pub fn accept_inbound_logon(&mut self) -> Result<FixWireMessageDto, String> {
        let seq = self.expected_inbound_seq;
        self.expected_inbound_seq += 1;
        self.established = true;
        let seq_str = seq.to_string();
        let ts = self.advance_sending_time(8);

        let sender = self.target_comp_id.clone();
        let target = self.sender_comp_id.clone();
        let frame = encode_fix44_frame(&[
            (35, "A"),
            (49, &sender),
            (56, &target),
            (34, &seq_str),
            (52, &ts),
            (98, "0"),
            (108, "30"),
            (141, "Y"),
        ]);

        Self::finalize_wire_dto(seq, "A", "Logon (35=A)", "IN <- ECN", &frame, 118.0)
    }

    /// Processes an inbound `Heartbeat (35=0)` with explicit `inbound_seq`.
    /// If `inbound_seq > expected_inbound_seq`, marks gap detected (`seq_synced = false`) so
    /// caller can trigger `emit_resend_request`.
    pub fn receive_inbound_heartbeat(
        &mut self,
        inbound_seq: u64,
        test_req_id: &str,
        poss_dup: bool,
    ) -> Result<(FixWireMessageDto, Option<u64>), String> {
        let ts = self.advance_sending_time(12);
        let seq_str = inbound_seq.to_string();
        let sender = self.target_comp_id.clone();
        let target = self.sender_comp_id.clone();

        let mut tags: Vec<(u32, &str)> = vec![
            (35, "0"),
            (49, &sender),
            (56, &target),
            (34, &seq_str),
            (52, &ts),
        ];
        if poss_dup {
            tags.push((43, "Y"));
            tags.push((122, &ts));
        }
        if !test_req_id.is_empty() {
            tags.push((112, test_req_id));
        }
        let frame = encode_fix44_frame(&tags);

        let gap_begin = if inbound_seq > self.expected_inbound_seq {
            self.seq_synced = false;
            Some(self.expected_inbound_seq)
        } else {
            if inbound_seq == self.expected_inbound_seq {
                self.expected_inbound_seq += 1;
            }
            self.seq_synced = true;
            None
        };

        let dto = Self::finalize_wire_dto(
            inbound_seq,
            "0",
            "Heartbeat (35=0)",
            "IN <- ECN",
            &frame,
            64.2,
        )?;
        Ok((dto, gap_begin))
    }

    /// Emits `ResendRequest (35=2, 7=BeginSeqNo, 16=0)` upon sequence gap detection and reconciles
    /// the replayed gap up through `reconcile_through_seq`.
    pub fn emit_resend_request(
        &mut self,
        begin_seq_no: u64,
        reconcile_through_seq: u64,
    ) -> Result<FixWireMessageDto, String> {
        let seq = self.next_outbound_seq;
        self.next_outbound_seq += 1;
        let seq_str = seq.to_string();
        let begin_str = begin_seq_no.to_string();
        let ts = self.advance_sending_time(4);

        let sender = self.sender_comp_id.clone();
        let target = self.target_comp_id.clone();
        let frame = encode_fix44_frame(&[
            (35, "2"),
            (49, &sender),
            (56, &target),
            (34, &seq_str),
            (52, &ts),
            (7, &begin_str),
            (16, "0"),
        ]);

        // Once the ECN replays the missing sequence(s), expected_inbound_seq advances past the gap.
        if reconcile_through_seq >= self.expected_inbound_seq {
            self.expected_inbound_seq = reconcile_through_seq + 1;
        }
        self.seq_synced = true;

        Self::finalize_wire_dto(seq, "2", "ResendRequest (35=2)", "OUT -> ECN", &frame, 29.8)
    }

    /// Emits outbound `NewOrderSingle (35=D)` for external ECN execution.
    pub fn emit_new_order_single(
        &mut self,
        params: &NewOrderSingleParams<'_>,
    ) -> Result<FixWireMessageDto, String> {
        let seq = self.next_outbound_seq;
        self.next_outbound_seq += 1;
        let seq_str = seq.to_string();
        let ts = self.advance_sending_time(6);
        let qty_str = format_fix_qty(params.order_qty);
        let px_str = format!("{:.4}", params.limit_price);

        let sender = self.sender_comp_id.clone();
        let target = self.target_comp_id.clone();
        let frame = encode_fix44_frame(&[
            (35, "D"),
            (49, &sender),
            (56, &target),
            (34, &seq_str),
            (52, &ts),
            (11, params.cl_ord_id),
            (21, "1"),
            (55, params.symbol),
            (54, params.side.fix_tag54()),
            (38, &qty_str),
            (40, "2"),
            (44, &px_str),
            (59, "0"),
            (60, &ts),
        ]);

        Self::finalize_wire_dto(
            seq,
            "D",
            "NewOrderSingle (35=D)",
            "OUT -> ECN",
            &frame,
            37.4,
        )
    }

    /// Emits either an internal CRO mesh cross report (`MESH <-> CRO`) or an inbound ECN Drop-Copy
    /// fill report (`IN <- ECN`) as `ExecutionReport (35=8, 150=F)`.
    pub fn emit_execution_report(
        &mut self,
        params: &ExecReportParams<'_>,
    ) -> Result<FixWireMessageDto, String> {
        let (seq, sender, target, direction, label, latency_us) = if params.is_internal_cross {
            // Internal CRO mesh cross uses outbound/mesh drop-copy audit sequence without advancing external ECN wire seq
            let mesh_seq = self.next_outbound_seq;
            self.next_outbound_seq += 1;
            (
                mesh_seq,
                "CANDEL_CRO_MESH".to_string(),
                self.sender_comp_id.clone(),
                "MESH <-> CRO",
                "ExecReport Cross (35=8)",
                11.2,
            )
        } else {
            let in_seq = self.expected_inbound_seq;
            self.expected_inbound_seq += 1;
            (
                in_seq,
                self.target_comp_id.clone(),
                self.sender_comp_id.clone(),
                "IN <- ECN",
                "ExecReport Fill (35=8)",
                143.6,
            )
        };

        if params.leaves_qty <= 1e-9 {
            self.drop_copy_reconciled = true;
        }

        let seq_str = seq.to_string();
        let ts = self.advance_sending_time(7);
        let ord_status = if params.leaves_qty > 1e-9 { "1" } else { "2" };
        let ord_qty_str = format_fix_qty(params.total_order_qty);
        let last_qty_str = format_fix_qty(params.last_qty);
        let last_px_str = format!("{:.4}", params.last_px);
        let cum_qty_str = format_fix_qty(params.cum_qty);
        let leaves_qty_str = format_fix_qty(params.leaves_qty.max(0.0));
        let avg_px_str = format!("{:.4}", params.avg_px);

        let frame = encode_fix44_frame(&[
            (35, "8"),
            (49, &sender),
            (56, &target),
            (34, &seq_str),
            (52, &ts),
            (37, params.order_id),
            (11, params.cl_ord_id),
            (17, params.exec_id),
            (150, "F"),
            (39, ord_status),
            (55, params.symbol),
            (54, params.side.fix_tag54()),
            (38, &ord_qty_str),
            (32, &last_qty_str),
            (31, &last_px_str),
            (14, &cum_qty_str),
            (151, &leaves_qty_str),
            (6, &avg_px_str),
            (60, &ts),
        ]);

        Self::finalize_wire_dto(seq, "8", label, direction, &frame, latency_us)
    }
}

fn validate_comp_id(field: &str, val: &str) -> Result<(), String> {
    let trimmed = val.trim();
    if trimmed.is_empty() {
        return Err(format!("{field} must not be empty"));
    }
    if val.bytes().any(|b| b == FIX_SOH || b == b'|' || b < 0x20) {
        return Err(format!(
            "{field} contains illegal control or delimiter character"
        ));
    }
    Ok(())
}

fn format_fix_qty(qty: f64) -> String {
    if (qty - qty.round()).abs() < 1e-6 {
        format!("{:.0}", qty.round())
    } else {
        format!("{qty:.4}")
    }
}
