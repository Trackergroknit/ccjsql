// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

//! Phase 12 (`v4.6`–`v5.0`): Institutional `FIX 4.4` Prime/ECN Wire Gateway, Hardware Security
//! Enclave Order & Vault Attestation (`FIDO2` / `TPM 2.0` / `Secure Enclave`), and Multi-Seat
//! Prop-Desk `CRO` Risk Mesh & Internal Pod Crossing Engine.

pub mod enclave;
pub mod fix44;
pub mod prop_cro;

use candel_core::Candle;
use serde::{Deserialize, Serialize};

pub use enclave::{
    attest_fix_gateway_order, hmac_sha256, verify_enclave_attestation, HardwareEnclaveProvider,
};
pub use fix44::{
    encode_fix44_frame, format_fix_utc_timestamp, parse_and_verify_fix44_frame, render_fix44_pipe,
    ExecReportParams, Fix44SessionEngine, FixOrderSide, NewOrderSingleParams, FIX44_BEGIN_STRING,
    FIX_SOH,
};
pub use prop_cro::{
    classify_pod_throttle_status, evaluate_prop_cro_and_cross, extract_market_micro_snapshot,
};

/// Institutional `FIX 4.4` gateway, hardware enclave attestation, and prop-desk CRO crossing request.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct FixGatewayRequest {
    pub symbol: String,
    pub sender_comp_id: String,
    pub target_comp_id: String,
    pub order_side: String, // "buy" or "sell"
    pub order_qty: f64,
    pub limit_price: Option<f64>,
    pub internal_crossing_enabled: bool,
    pub hardware_enclave_mode: String, // "fido2_yubikey", "tpm2_win_hello", "macos_secure_enclave"
}

impl Default for FixGatewayRequest {
    fn default() -> Self {
        Self {
            symbol: "NASDAQ:NVDA".to_string(),
            sender_comp_id: "CANDEL_PROP_01".to_string(),
            target_comp_id: "PRIME_ECN_NY4".to_string(),
            order_side: "buy".to_string(),
            order_qty: 500.0,
            limit_price: None,
            internal_crossing_enabled: true,
            hardware_enclave_mode: "fido2_yubikey".to_string(),
        }
    }
}

/// Verified `FIX 4.4` wire blotter entry with pipe-rendered frame and Tag `10` checksum audit.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FixWireMessageDto {
    pub seq_num: u64,
    pub msg_type: String,       // "A", "0", "D", "8", "2"
    pub msg_label: String, // "Logon (35=A)", "NewOrderSingle (35=D)", "ExecReport Cross (35=8)", "ExecReport Fill (35=8)", "Heartbeat (35=0)", "ResendRequest (35=2)"
    pub direction: String, // "OUT -> ECN", "IN <- ECN", "MESH <-> CRO"
    pub raw_fix_pipe: String, // Pipe-rendered FIX 4.4 frame e.g. "8=FIX.4.4|9=138|35=D|49=CANDEL_PROP_01|...|10=184|"
    pub checksum_tag10: String, // Exact 3-digit zero-padded checksum e.g. "184"
    pub checksum_valid: bool,
    pub latency_us: f64,
}

/// Hardware security enclave cryptographic order & vault attestation record.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnclaveAttestationDto {
    pub provider_label: String,
    pub key_fingerprint_hex: String,
    pub challenge_sha256_hex: String,
    pub signature_hex: String,
    pub attested_action: String,
    pub verified: bool,
}

/// Per-pod prop-desk inventory, drawdown, `99% VaR`, and CRO auto-throttle telemetry.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PropPodRiskDto {
    pub pod_id: String,
    pub trader_handle: String,
    pub net_position_qty: f64,
    pub gross_exposure_usd: f64,
    pub daily_pnl_usd: f64,
    pub drawdown_pct: f64,
    pub var_99_usd: f64,
    pub throttle_status: String, // "Active (1.00×)", "Throttled (0.50×)", "CRO Lockout"
}

/// Internal consolidated-Mid dark cross match between prop pods prior to external ECN routing.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InternalCrossMatchDto {
    pub buy_pod: String,
    pub sell_pod: String,
    pub crossed_qty: f64,
    pub mid_cross_price: f64,
    pub spread_saved_usd: f64,
    pub external_residual_qty: f64,
}

/// Firm-wide Chief Risk Officer (`CRO`) netting & covariance-diversified tail-risk summary.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CroMeshSummaryDto {
    pub transport_protocol: String,
    pub firm_gross_exposure_usd: f64,
    pub firm_net_exposure_usd: f64,
    pub firm_var_99_usd: f64,
    pub firm_cvar_99_usd: f64,
    pub netting_efficiency_pct: f64,
    pub internal_crosses: Vec<InternalCrossMatchDto>,
}

/// Complete `FIX 4.4` institutional gateway, enclave attestation, and prop-desk CRO report.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FixGatewayReport {
    pub symbol: String,
    pub fix_version: String,    // "FIX.4.4"
    pub session_status: String, // e.g. "ESTABLISHED · SeqSynced · Drop-Copy Reconciled"
    pub wire_blotter: Vec<FixWireMessageDto>,
    pub enclave: EnclaveAttestationDto,
    pub pods: Vec<PropPodRiskDto>,
    pub cro_summary: CroMeshSummaryDto,
}

/// Runs the end-to-end `v5.0` `FIX 4.4` Prime/ECN Session Engine, Hardware Enclave Order
/// Attestation (`CANDEL-ENCLAVE-ATTEST-V5`), and Multi-Seat Prop-Desk `CRO` Internal Crossing Suite.
pub fn run_fix_prop_gateway_suite(
    symbol: &str,
    candles: &[Candle],
    req: &FixGatewayRequest,
) -> Result<FixGatewayReport, String> {
    let effective_symbol = if !symbol.trim().is_empty() {
        symbol.trim()
    } else {
        req.symbol.trim()
    };
    if effective_symbol.is_empty() {
        return Err("symbol must not be empty".to_string());
    }
    if effective_symbol
        .bytes()
        .any(|b| b == FIX_SOH || b == b'|' || b < 0x20)
    {
        return Err("symbol contains illegal FIX delimiter or control character".to_string());
    }

    let last_candle = candles.last().ok_or_else(|| {
        "FIX 4.4 gateway suite requires at least one OHLCV candle for consolidated pricing"
            .to_string()
    })?;
    let side = FixOrderSide::parse(&req.order_side)?;

    // 1. Hardware Enclave Cryptographic Attestation & Immediate Self-Verification
    let enclave = attest_fix_gateway_order(effective_symbol, req)?;
    if !verify_enclave_attestation(&enclave, effective_symbol, req) {
        return Err("hardware enclave attestation self-verification failed".to_string());
    }

    // 2. Multi-Seat Prop-Desk CRO Risk Mesh & Consolidated Mid Internal Pod Crossing
    let cro = evaluate_prop_cro_and_cross(
        candles,
        &req.sender_comp_id,
        side,
        req.order_qty,
        req.internal_crossing_enabled,
    )?;

    // 3. Deterministic FIX 4.4 Wire Session Lifecycle + Drop-Copy Execution Blotter
    let mut session = Fix44SessionEngine::new(
        req.sender_comp_id.trim(),
        req.target_comp_id.trim(),
        last_candle.timestamp_ns,
    )?;
    let mut wire_blotter = Vec::with_capacity(7);

    // 3a. Session Logon Handshake (35=A)
    wire_blotter.push(session.emit_outbound_logon()?);
    wire_blotter.push(session.accept_inbound_logon()?);

    // 3b. Inbound sequence gap detection (seq 3 arrives while expecting 2) -> ResendRequest (35=2) -> Heartbeat replay (35=0)
    let (gap_hb, gap_begin) = session.receive_inbound_heartbeat(3, "NY4-SYNC-01", false)?;
    wire_blotter.push(gap_hb);
    if let Some(begin_seq) = gap_begin {
        wire_blotter.push(session.emit_resend_request(begin_seq, 3)?);
        let (replayed_hb, _) =
            session.receive_inbound_heartbeat(begin_seq, "NY4-REPLAY-02", true)?;
        wire_blotter.push(replayed_hb);
    }

    let id_suffix = enclave.challenge_sha256_hex[..10].to_ascii_uppercase();
    let cl_ord_id = format!("CNDL-{id_suffix}");

    // 3c. Internal CRO Mesh Consolidated-Mid Cross ExecutionReport (35=8) BEFORE external routing
    if cro.total_crossed_qty > 1e-9 {
        let cross_order_id = format!("CRO-X-{id_suffix}");
        let cross_exec_id = format!("EX-CRO-{id_suffix}");
        wire_blotter.push(session.emit_execution_report(&ExecReportParams {
            order_id: &cross_order_id,
            cl_ord_id: &cl_ord_id,
            exec_id: &cross_exec_id,
            symbol: effective_symbol,
            side,
            total_order_qty: req.order_qty,
            last_qty: cro.total_crossed_qty,
            last_px: cro.market.mid_price,
            cum_qty: cro.total_crossed_qty,
            leaves_qty: cro.external_residual_qty,
            avg_px: cro.market.mid_price,
            is_internal_cross: true,
        })?);
    }

    // 3d. External FIX 4.4 NewOrderSingle (35=D) + Drop-Copy ExecutionReport Fill (35=8) for residual qty
    if cro.external_residual_qty > 1e-9 {
        let routed_limit_px = req.limit_price.unwrap_or(match side {
            FixOrderSide::Buy => cro.market.ask_price,
            FixOrderSide::Sell => cro.market.bid_price,
        });
        let ecn_fill_px = match (side, req.limit_price) {
            (FixOrderSide::Buy, Some(lmt)) => lmt.min(cro.market.ask_price),
            (FixOrderSide::Buy, None) => cro.market.ask_price,
            (FixOrderSide::Sell, Some(lmt)) => lmt.max(cro.market.bid_price),
            (FixOrderSide::Sell, None) => cro.market.bid_price,
        };

        wire_blotter.push(session.emit_new_order_single(&NewOrderSingleParams {
            cl_ord_id: &cl_ord_id,
            symbol: effective_symbol,
            side,
            order_qty: cro.external_residual_qty,
            limit_price: routed_limit_px,
        })?);

        let blended_avg_px = (cro.total_crossed_qty * cro.market.mid_price
            + cro.external_residual_qty * ecn_fill_px)
            / req.order_qty;
        let ecn_order_id = format!("NY4-ORD-{id_suffix}");
        let ecn_exec_id = format!("EX-NY4-{id_suffix}");

        wire_blotter.push(session.emit_execution_report(&ExecReportParams {
            order_id: &ecn_order_id,
            cl_ord_id: &cl_ord_id,
            exec_id: &ecn_exec_id,
            symbol: effective_symbol,
            side,
            total_order_qty: req.order_qty,
            last_qty: cro.external_residual_qty,
            last_px: ecn_fill_px,
            cum_qty: req.order_qty,
            leaves_qty: 0.0,
            avg_px: blended_avg_px,
            is_internal_cross: false,
        })?);
    }

    Ok(FixGatewayReport {
        symbol: effective_symbol.to_string(),
        fix_version: FIX44_BEGIN_STRING.to_string(),
        session_status: session.session_status_label(),
        wire_blotter,
        enclave,
        pods: cro.pods,
        cro_summary: cro.summary,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use candel_core::generate_synthetic_candles;

    fn sample_candles() -> Vec<Candle> {
        generate_synthetic_candles(180, 142.50, 60)
    }

    fn pipe_to_soh_bytes(pipe_frame: &str) -> Vec<u8> {
        pipe_frame
            .bytes()
            .map(|b| if b == b'|' { FIX_SOH } else { b })
            .collect()
    }

    #[test]
    fn fix44_encode_and_parse_roundtrip_exact_body_len_and_mod256_checksum() {
        let raw = encode_fix44_frame(&[
            (35, "D"),
            (49, "CANDEL_PROP_01"),
            (56, "PRIME_ECN_NY4"),
            (34, "3"),
            (52, "20261214-14:30:00.000"),
            (11, "CNDL-0001"),
            (55, "NASDAQ:NVDA"),
            (54, "1"),
            (38, "180"),
            (40, "2"),
            (44, "142.5500"),
            (59, "0"),
            (60, "20261214-14:30:00.000"),
        ]);

        assert!(raw.starts_with(b"8=FIX.4.4\x019="));
        assert_eq!(raw.last().copied(), Some(FIX_SOH));

        let parsed = parse_and_verify_fix44_frame(&raw).expect("valid FIX 4.4 frame");
        assert_eq!(parsed[0], (8, "FIX.4.4".to_string()));
        assert_eq!(parsed[2], (35, "D".to_string()));

        // Independent manual verification of BodyLength (9=) and CheckSum (10=)
        let trailer_idx = raw.len() - 7;
        assert_eq!(&raw[trailer_idx..trailer_idx + 3], b"10=");
        let second_soh = raw[10..]
            .iter()
            .position(|&b| b == FIX_SOH)
            .map(|p| 10 + p)
            .unwrap();
        let expected_body_len = trailer_idx - (second_soh + 1);
        assert_eq!(parsed[1], (9, expected_body_len.to_string()));

        let expected_chk: u32 = raw[..trailer_idx]
            .iter()
            .map(|&b| u32::from(b))
            .sum::<u32>()
            % 256;
        assert_eq!(parsed.last().unwrap(), &(10, format!("{expected_chk:03}")));
    }

    #[test]
    fn fix44_parser_rejects_corrupted_checksum_and_body_length_tampering() {
        let raw = encode_fix44_frame(&[
            (35, "A"),
            (49, "CANDEL_PROP_01"),
            (56, "PRIME_ECN_NY4"),
            (34, "1"),
            (52, "20261214-14:30:00.000"),
            (98, "0"),
            (108, "30"),
            (141, "Y"),
        ]);

        // 1. Flip a character inside SenderCompID -> CheckSum (10=) mismatch
        let mut bad_chk = raw.clone();
        let pos = bad_chk
            .windows(6)
            .position(|w| w == b"CANDEL")
            .expect("SenderCompID present");
        bad_chk[pos] = b'X';
        let err_chk = parse_and_verify_fix44_frame(&bad_chk).unwrap_err();
        assert!(err_chk.contains("CheckSum mismatch"), "got: {err_chk}");

        // 2. Append extra byte inside body without updating 9= -> BodyLength (9=) mismatch
        let mut bad_len = raw.clone();
        bad_len.insert(pos, b'Z');
        let err_len = parse_and_verify_fix44_frame(&bad_len).unwrap_err();
        assert!(err_len.contains("BodyLength mismatch"), "got: {err_len}");

        // 3. Invalid BeginString (8=FIX.4.2) and missing trailing SOH
        let mut bad_ver = raw.clone();
        bad_ver[8] = b'2';
        assert!(parse_and_verify_fix44_frame(&bad_ver).is_err());
        assert!(parse_and_verify_fix44_frame(&raw[..raw.len() - 1]).is_err());
    }

    #[test]
    fn fix44_session_state_machine_sequence_gap_triggers_resend_request() {
        let mut engine =
            Fix44SessionEngine::new("CANDEL_PROP_01", "PRIME_ECN_NY4", 1_760_000_000_000_000_000)
                .unwrap();

        let out_logon = engine.emit_outbound_logon().unwrap();
        assert_eq!(out_logon.seq_num, 1);
        assert_eq!(out_logon.msg_type, "A");
        assert_eq!(engine.next_outbound_seq(), 2);

        let in_logon = engine.accept_inbound_logon().unwrap();
        assert_eq!(in_logon.seq_num, 1);
        assert_eq!(engine.expected_inbound_seq(), 2);

        // Inbound Heartbeat jumps to 34=4 while expecting 2 -> triggers gap at BeginSeqNo=2
        let (hb_gap, gap_begin) = engine
            .receive_inbound_heartbeat(4, "GAP-TEST", false)
            .unwrap();
        assert_eq!(hb_gap.seq_num, 4);
        assert_eq!(gap_begin, Some(2));
        assert!(engine.session_status_label().contains("GapRecovery"));

        let resend = engine.emit_resend_request(2, 4).unwrap();
        assert_eq!(resend.msg_type, "2");
        assert_eq!(resend.msg_label, "ResendRequest (35=2)");
        assert!(resend.raw_fix_pipe.contains("|35=2|"));
        assert!(resend.raw_fix_pipe.contains("|7=2|16=0|"));
        assert_eq!(engine.expected_inbound_seq(), 5);
        assert!(engine.session_status_label().contains("SeqSynced"));
    }

    #[test]
    fn enclave_rfc4231_hmac_sha256_and_all_hardware_providers_verify() {
        // Official IETF RFC 4231 Test Case 2 for HMAC-SHA256
        let mac = hmac_sha256(b"Jefe", b"what do ya want for nothing?");
        let expected_hex = "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843";
        let actual_hex: String = mac.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(actual_hex, expected_hex);

        let mut fingerprints = Vec::new();
        for mode in ["fido2_yubikey", "tpm2_win_hello", "macos_secure_enclave"] {
            let req = FixGatewayRequest {
                hardware_enclave_mode: mode.to_string(),
                limit_price: Some(142.75),
                ..FixGatewayRequest::default()
            };
            let dto = attest_fix_gateway_order("NASDAQ:NVDA", &req).unwrap();
            assert!(dto.verified);
            assert_eq!(dto.key_fingerprint_hex.len(), 32);
            assert_eq!(dto.challenge_sha256_hex.len(), 64);
            assert_eq!(dto.signature_hex.len(), 64);
            assert!(verify_enclave_attestation(&dto, "NASDAQ:NVDA", &req));
            fingerprints.push(dto.key_fingerprint_hex);
        }
        // Every hardware provider derives a cryptographically distinct root key fingerprint
        assert_ne!(fingerprints[0], fingerprints[1]);
        assert_ne!(fingerprints[1], fingerprints[2]);
        assert_ne!(fingerprints[0], fingerprints[2]);
    }

    #[test]
    fn enclave_verification_rejects_tampered_signature_qty_price_and_mode() {
        let req = FixGatewayRequest {
            limit_price: Some(142.50),
            ..FixGatewayRequest::default()
        };
        let dto = attest_fix_gateway_order("NASDAQ:NVDA", &req).unwrap();
        assert!(verify_enclave_attestation(&dto, "NASDAQ:NVDA", &req));

        // Tamper signature hex
        let mut bad_sig = dto.clone();
        let replacement = if bad_sig.signature_hex.starts_with('a') {
            "b"
        } else {
            "a"
        };
        bad_sig.signature_hex.replace_range(0..1, replacement);
        assert!(!verify_enclave_attestation(&bad_sig, "NASDAQ:NVDA", &req));

        // Tamper order quantity
        let mut tampered_qty = req.clone();
        tampered_qty.order_qty = 500.01;
        assert!(!verify_enclave_attestation(
            &dto,
            "NASDAQ:NVDA",
            &tampered_qty
        ));

        // Tamper limit price
        let mut tampered_px = req.clone();
        tampered_px.limit_price = Some(142.51);
        assert!(!verify_enclave_attestation(
            &dto,
            "NASDAQ:NVDA",
            &tampered_px
        ));

        // Tamper enclave hardware provider mode
        let mut tampered_mode = req.clone();
        tampered_mode.hardware_enclave_mode = "tpm2_win_hello".to_string();
        assert!(!verify_enclave_attestation(
            &dto,
            "NASDAQ:NVDA",
            &tampered_mode
        ));

        // Tamper symbol
        assert!(!verify_enclave_attestation(&dto, "NASDAQ:AMD", &req));
    }

    #[test]
    fn prop_cro_internal_crossing_reduces_external_fix_qty_and_saves_spread() {
        let candles = sample_candles();
        let req = FixGatewayRequest::default(); // Buy 500, internal_crossing_enabled = true
        let report = run_fix_prop_gateway_suite("NASDAQ:NVDA", &candles, &req).unwrap();

        assert_eq!(report.fix_version, "FIX.4.4");
        assert_eq!(
            report.session_status,
            "ESTABLISHED · SeqSynced · Drop-Copy Reconciled"
        );
        assert!(!report.cro_summary.internal_crosses.is_empty());

        let total_crossed: f64 = report
            .cro_summary
            .internal_crosses
            .iter()
            .map(|c| c.crossed_qty)
            .sum();
        let total_spread_saved: f64 = report
            .cro_summary
            .internal_crosses
            .iter()
            .map(|c| c.spread_saved_usd)
            .sum();
        let final_residual = report
            .cro_summary
            .internal_crosses
            .last()
            .unwrap()
            .external_residual_qty;

        // POD-SIGMA (-250 * 0.80 = 200) + POD-MACRO (-150 * 0.80 = 120) = 320 crossed, 180 residual
        assert!((total_crossed - 320.0).abs() < 1e-6);
        assert!((final_residual - 180.0).abs() < 1e-6);
        assert!((total_crossed + final_residual - req.order_qty).abs() < 1e-6);
        assert!(total_spread_saved > 0.0);

        // Verify internal MESH <-> CRO 35=8 cross report AND external 35=D with 38=180 residual!
        assert!(report
            .wire_blotter
            .iter()
            .any(|m| m.direction == "MESH <-> CRO" && m.msg_label == "ExecReport Cross (35=8)"));
        let nos = report
            .wire_blotter
            .iter()
            .find(|m| m.msg_type == "D")
            .expect("external residual NewOrderSingle present");
        assert!(
            nos.raw_fix_pipe.contains("|38=180|"),
            "expected residual 38=180 in {}",
            nos.raw_fix_pipe
        );
    }

    #[test]
    fn prop_cro_disabling_internal_crossing_routes_full_qty_to_external_ecn() {
        let candles = sample_candles();
        let req = FixGatewayRequest {
            internal_crossing_enabled: false,
            order_qty: 500.0,
            ..FixGatewayRequest::default()
        };
        let report = run_fix_prop_gateway_suite("NASDAQ:NVDA", &candles, &req).unwrap();

        assert!(report.cro_summary.internal_crosses.is_empty());
        assert!(!report
            .wire_blotter
            .iter()
            .any(|m| m.direction == "MESH <-> CRO"));

        let nos = report
            .wire_blotter
            .iter()
            .find(|m| m.msg_type == "D")
            .expect("NewOrderSingle present");
        assert!(nos.raw_fix_pipe.contains("|38=500|"));
    }

    #[test]
    fn prop_cro_small_order_fully_internalized_with_zero_external_leakage() {
        let candles = sample_candles();
        let req = FixGatewayRequest {
            order_qty: 150.0,
            internal_crossing_enabled: true,
            ..FixGatewayRequest::default()
        };
        let report = run_fix_prop_gateway_suite("NASDAQ:NVDA", &candles, &req).unwrap();

        assert_eq!(report.cro_summary.internal_crosses.len(), 1);
        assert!((report.cro_summary.internal_crosses[0].crossed_qty - 150.0).abs() < 1e-6);
        assert!(report.cro_summary.internal_crosses[0].external_residual_qty < 1e-9);

        // Zero external 35=D leakage when 100% internalized in CRO dark mesh
        assert!(!report.wire_blotter.iter().any(|m| m.msg_type == "D"));
        assert!(report
            .wire_blotter
            .iter()
            .any(|m| m.msg_label == "ExecReport Cross (35=8)"));
        assert_eq!(
            report.session_status,
            "ESTABLISHED · SeqSynced · Drop-Copy Reconciled"
        );
    }

    #[test]
    fn prop_cro_sell_side_crosses_against_long_pods_respecting_throttle_cap() {
        let candles = sample_candles();
        let req = FixGatewayRequest {
            order_side: "sell".to_string(),
            order_qty: 500.0,
            internal_crossing_enabled: true,
            ..FixGatewayRequest::default()
        };
        let report = run_fix_prop_gateway_suite("NASDAQ:NVDA", &candles, &req).unwrap();

        // Opposite inventory to "sell" means positive (long) pods exist
        assert!(report.pods.iter().any(|p| p.net_position_qty > 0.0));
        // POD-ALPHA: 620 * 0.45 * 1.0 = 279.0; POD-DELTA (Throttled 0.50x): 240 * 0.50 * 0.50 = 60.0 -> 339.0 total
        let crossed_sum: f64 = report
            .cro_summary
            .internal_crosses
            .iter()
            .map(|c| c.crossed_qty)
            .sum();
        assert!((crossed_sum - 339.0).abs() < 1e-6);

        let nos = report
            .wire_blotter
            .iter()
            .find(|m| m.msg_type == "D")
            .unwrap();
        assert!(nos.raw_fix_pipe.contains("|54=2|"));
        assert!(nos.raw_fix_pipe.contains("|38=161|"));
    }

    #[test]
    fn prop_cro_firm_cvar_exceeds_var_and_netting_efficiency_exact() {
        let candles = sample_candles();
        let req = FixGatewayRequest::default();
        let report = run_fix_prop_gateway_suite("NASDAQ:NVDA", &candles, &req).unwrap();

        assert_eq!(report.pods.len(), 4);
        assert!(report.pods.iter().any(|p| p.net_position_qty < 0.0));
        assert!(report
            .pods
            .iter()
            .any(|p| p.throttle_status == "Throttled (0.50×)"));
        assert_eq!(classify_pod_throttle_status(1.2), "Active (1.00×)");
        assert_eq!(classify_pod_throttle_status(4.0), "Throttled (0.50×)");
        assert_eq!(classify_pod_throttle_status(6.5), "CRO Lockout");

        let cro = &report.cro_summary;
        assert!(cro.firm_gross_exposure_usd > cro.firm_net_exposure_usd);
        assert!(cro.firm_var_99_usd > 0.0);
        assert!(cro.firm_cvar_99_usd > cro.firm_var_99_usd);

        // Covariance diversification + cross-pod netting must yield firm VaR strictly below undiversified sum
        let undiversified_var_sum: f64 = report.pods.iter().map(|p| p.var_99_usd).sum();
        assert!(cro.firm_var_99_usd < undiversified_var_sum);

        let expected_eff = (1.0 - cro.firm_net_exposure_usd / cro.firm_gross_exposure_usd) * 100.0;
        assert!((cro.netting_efficiency_pct - expected_eff).abs() < 1e-9);
    }

    #[test]
    fn all_wire_blotter_frames_pass_strict_soh_reverification_and_json_serde() {
        let candles = sample_candles();
        let req = FixGatewayRequest::default();
        let report = run_fix_prop_gateway_suite("NASDAQ:NVDA", &candles, &req).unwrap();

        assert!(report.wire_blotter.len() >= 6);
        for msg in &report.wire_blotter {
            assert!(msg.checksum_valid);
            assert_eq!(msg.checksum_tag10.len(), 3);
            let soh = pipe_to_soh_bytes(&msg.raw_fix_pipe);
            let tags = parse_and_verify_fix44_frame(&soh).expect("blotter frame must verify");
            assert_eq!(tags[2], (35, msg.msg_type.clone()));
            assert_eq!(tags.last().unwrap(), &(10, msg.checksum_tag10.clone()));
        }

        // Verify snake_case JSON contract serialization & default deserialization
        let empty_req: FixGatewayRequest = serde_json::from_str("{}").unwrap();
        assert_eq!(empty_req.symbol, "NASDAQ:NVDA");
        assert_eq!(empty_req.hardware_enclave_mode, "fido2_yubikey");

        let json = serde_json::to_string(&report).unwrap();
        assert!(json.contains("\"wire_blotter\""));
        assert!(json.contains("\"cro_summary\""));
        assert!(json.contains("\"firm_cvar_99_usd\""));
        let decoded: FixGatewayReport = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded.wire_blotter.len(), report.wire_blotter.len());
    }

    #[test]
    fn gateway_suite_rejects_invalid_inputs_cleanly() {
        let candles = sample_candles();
        let base = FixGatewayRequest::default();

        assert!(run_fix_prop_gateway_suite("NASDAQ:NVDA", &[], &base).is_err());

        let bad_qty = FixGatewayRequest {
            order_qty: -10.0,
            ..base.clone()
        };
        assert!(run_fix_prop_gateway_suite("NASDAQ:NVDA", &candles, &bad_qty).is_err());

        let bad_side = FixGatewayRequest {
            order_side: "short_ naked".to_string(),
            ..base.clone()
        };
        assert!(run_fix_prop_gateway_suite("NASDAQ:NVDA", &candles, &bad_side).is_err());

        let bad_mode = FixGatewayRequest {
            hardware_enclave_mode: "software_plaintext".to_string(),
            ..base.clone()
        };
        assert!(run_fix_prop_gateway_suite("NASDAQ:NVDA", &candles, &bad_mode).is_err());

        let bad_comp = FixGatewayRequest {
            sender_comp_id: "BAD|COMP".to_string(),
            ..base
        };
        assert!(run_fix_prop_gateway_suite("NASDAQ:NVDA", &candles, &bad_comp).is_err());
    }
}
