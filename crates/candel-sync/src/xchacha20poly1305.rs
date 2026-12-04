// 📡 Trading signals: https://194-242-56-10.sslip.io/m/gh
// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

//! Pure-Rust implementation of RFC 8439 `ChaCha20-Poly1305` and `draft-irtf-cfrg-xchacha`
//! `XChaCha20-Poly1305` (256-bit key, 192-bit extended nonce, 128-bit constant-time verified MAC tag)
//! plus 100,000-round PBKDF-HMAC-SHA256 passphrase key & blinded channel ID derivation.

use sha2::{Digest, Sha256};
use thiserror::Error;

const PBKDF_ROUNDS: u32 = 100_000;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum SyncCryptoError {
    #[error("sync passphrase must be at least 8 characters")]
    WeakPassphrase,
    #[error(
        "ciphertext authentication failed (invalid XChaCha20-Poly1305 key or tampered payload)"
    )]
    AuthenticationFailed,
    #[error("malformed encrypted envelope: {0}")]
    MalformedEnvelope(String),
}

/// Derives a 256-bit `XChaCha20-Poly1305` encryption key and a relay-blinded public `channel_id`
/// (`ch_<20 hex chars>`) from a user passphrase. The relay server only ever sees `channel_id`
/// and opaque ciphertext envelopes.
pub fn derive_sync_key_and_channel(
    passphrase: &str,
) -> Result<([u8; 32], String), SyncCryptoError> {
    let trimmed = passphrase.trim();
    if trimmed.len() < 8 {
        return Err(SyncCryptoError::WeakPassphrase);
    }

    // Domain-separated 100,000-round PBKDF2-HMAC-SHA256 single-block derivation (dkLen = 32)
    let salt = b"candel.app::e2ee-xchacha20poly1305::v3";
    let key = pbkdf2_hmac_sha256_32(trimmed.as_bytes(), salt, PBKDF_ROUNDS);

    let mut ch_hasher = Sha256::new();
    ch_hasher.update(b"candel.app::blinded-relay-channel::");
    ch_hasher.update(key);
    let digest = ch_hasher.finalize();
    let channel_id = format!("ch_{}", hex_encode(&digest[..10]));

    Ok((key, channel_id))
}

fn hmac_sha256(key: &[u8], msg: &[u8]) -> [u8; 32] {
    let mut k_block = [0u8; 64];
    if key.len() > 64 {
        let hashed = Sha256::digest(key);
        k_block[..32].copy_from_slice(&hashed);
    } else {
        k_block[..key.len()].copy_from_slice(key);
    }

    let mut ipad = [0x36u8; 64];
    let mut opad = [0x5cu8; 64];
    for i in 0..64 {
        ipad[i] ^= k_block[i];
        opad[i] ^= k_block[i];
    }

    let mut inner = Sha256::new();
    inner.update(ipad);
    inner.update(msg);
    let inner_out = inner.finalize();

    let mut outer = Sha256::new();
    outer.update(opad);
    outer.update(inner_out);
    let out = outer.finalize();
    let mut arr = [0u8; 32];
    arr.copy_from_slice(&out);
    arr
}

fn pbkdf2_hmac_sha256_32(password: &[u8], salt: &[u8], iterations: u32) -> [u8; 32] {
    let mut salt_idx = Vec::with_capacity(salt.len() + 4);
    salt_idx.extend_from_slice(salt);
    salt_idx.extend_from_slice(&1u32.to_be_bytes());

    let mut u = hmac_sha256(password, &salt_idx);
    let mut t = u;
    for _ in 1..iterations {
        u = hmac_sha256(password, &u);
        for i in 0..32 {
            t[i] ^= u[i];
        }
    }
    t
}

pub fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

#[inline]
fn quarter_round(state: &mut [u32; 16], a: usize, b: usize, c: usize, d: usize) {
    state[a] = state[a].wrapping_add(state[b]);
    state[d] ^= state[a];
    state[d] = state[d].rotate_left(16);

    state[c] = state[c].wrapping_add(state[d]);
    state[b] ^= state[c];
    state[b] = state[b].rotate_left(12);

    state[a] = state[a].wrapping_add(state[b]);
    state[d] ^= state[a];
    state[d] = state[d].rotate_left(8);

    state[c] = state[c].wrapping_add(state[d]);
    state[b] ^= state[c];
    state[b] = state[b].rotate_left(7);
}

#[inline]
fn chacha20_rounds(working: &mut [u32; 16]) {
    for _ in 0..10 {
        // Column rounds
        quarter_round(working, 0, 4, 8, 12);
        quarter_round(working, 1, 5, 9, 13);
        quarter_round(working, 2, 6, 10, 14);
        quarter_round(working, 3, 7, 11, 15);
        // Diagonal rounds
        quarter_round(working, 0, 5, 10, 15);
        quarter_round(working, 1, 6, 11, 12);
        quarter_round(working, 2, 7, 8, 13);
        quarter_round(working, 3, 4, 9, 14);
    }
}

/// `HChaCha20` 256-bit subkey derivation from a 32-byte master key and 16-byte nonce prefix
/// (`draft-irtf-cfrg-xchacha` Section 2.2).
pub fn hchacha20(key: &[u8; 32], nonce16: &[u8; 16]) -> [u8; 32] {
    let mut st = [0u32; 16];
    st[0] = 0x6170_7865;
    st[1] = 0x3320_646e;
    st[2] = 0x7962_2d32;
    st[3] = 0x6b20_6574;
    for i in 0..8 {
        st[4 + i] = u32::from_le_bytes(key[i * 4..(i + 1) * 4].try_into().unwrap());
    }
    for i in 0..4 {
        st[12 + i] = u32::from_le_bytes(nonce16[i * 4..(i + 1) * 4].try_into().unwrap());
    }

    chacha20_rounds(&mut st);

    let mut subkey = [0u8; 32];
    for i in 0..4 {
        subkey[i * 4..(i + 1) * 4].copy_from_slice(&st[i].to_le_bytes());
    }
    for i in 0..4 {
        subkey[16 + i * 4..16 + (i + 1) * 4].copy_from_slice(&st[12 + i].to_le_bytes());
    }
    subkey
}

fn chacha20_block(key: &[u8; 32], counter: u32, nonce12: &[u8; 12]) -> [u8; 64] {
    let mut init = [0u32; 16];
    init[0] = 0x6170_7865;
    init[1] = 0x3320_646e;
    init[2] = 0x7962_2d32;
    init[3] = 0x6b20_6574;
    for i in 0..8 {
        init[4 + i] = u32::from_le_bytes(key[i * 4..(i + 1) * 4].try_into().unwrap());
    }
    init[12] = counter;
    for i in 0..3 {
        init[13 + i] = u32::from_le_bytes(nonce12[i * 4..(i + 1) * 4].try_into().unwrap());
    }

    let mut working = init;
    chacha20_rounds(&mut working);

    let mut out = [0u8; 64];
    for i in 0..16 {
        let word = working[i].wrapping_add(init[i]);
        out[i * 4..(i + 1) * 4].copy_from_slice(&word.to_le_bytes());
    }
    out
}

fn chacha20_xor(key: &[u8; 32], initial_counter: u32, nonce12: &[u8; 12], data: &mut [u8]) {
    let mut counter = initial_counter;
    for chunk in data.chunks_mut(64) {
        let keystream = chacha20_block(key, counter, nonce12);
        counter = counter.wrapping_add(1);
        for (b, &k) in chunk.iter_mut().zip(keystream.iter()) {
            *b ^= k;
        }
    }
}

/// RFC 8439 Section 2.5 `Poly1305` 16-byte MAC using 26-bit limb arithmetic mod `2^130 - 5`.
pub fn poly1305_mac(one_time_key: &[u8; 32], msg: &[u8]) -> [u8; 16] {
    // Clamp r per RFC 8439 Section 2.5
    let mut r_bytes = [0u8; 16];
    r_bytes.copy_from_slice(&one_time_key[..16]);
    r_bytes[3] &= 15;
    r_bytes[7] &= 15;
    r_bytes[11] &= 15;
    r_bytes[15] &= 15;
    r_bytes[4] &= 252;
    r_bytes[8] &= 252;
    r_bytes[12] &= 252;

    let t0 = u32::from_le_bytes(r_bytes[0..4].try_into().unwrap()) as u64;
    let t1 = u32::from_le_bytes(r_bytes[4..8].try_into().unwrap()) as u64;
    let t2 = u32::from_le_bytes(r_bytes[8..12].try_into().unwrap()) as u64;
    let t3 = u32::from_le_bytes(r_bytes[12..16].try_into().unwrap()) as u64;

    let r0 = t0 & 0x03ff_ffff;
    let r1 = ((t0 >> 26) | (t1 << 6)) & 0x03ff_ff03;
    let r2 = ((t1 >> 20) | (t2 << 12)) & 0x03ff_c0ff;
    let r3 = ((t2 >> 14) | (t3 << 18)) & 0x03f0_3fff;
    let r4 = (t3 >> 8) & 0x000f_ffff;

    let s1 = r1 * 5;
    let s2 = r2 * 5;
    let s3 = r3 * 5;
    let s4 = r4 * 5;

    let mut h0 = 0u64;
    let mut h1 = 0u64;
    let mut h2 = 0u64;
    let mut h3 = 0u64;
    let mut h4 = 0u64;

    for chunk in msg.chunks(16) {
        let mut block = [0u8; 17];
        block[..chunk.len()].copy_from_slice(chunk);
        block[chunk.len()] = 1;
        let hibit = if chunk.len() == 16 { 1u64 << 24 } else { 0u64 };

        let b0 = u32::from_le_bytes(block[0..4].try_into().unwrap()) as u64;
        let b1 = u32::from_le_bytes(block[4..8].try_into().unwrap()) as u64;
        let b2 = u32::from_le_bytes(block[8..12].try_into().unwrap()) as u64;
        let b3 = u32::from_le_bytes(block[12..16].try_into().unwrap()) as u64;

        h0 += b0 & 0x03ff_ffff;
        h1 += ((b0 >> 26) | (b1 << 6)) & 0x03ff_ffff;
        h2 += ((b1 >> 20) | (b2 << 12)) & 0x03ff_ffff;
        h3 += ((b2 >> 14) | (b3 << 18)) & 0x03ff_ffff;
        h4 += (b3 >> 8) | hibit;

        let d0 = h0 * r0 + h1 * s4 + h2 * s3 + h3 * s2 + h4 * s1;
        let mut d1 = h0 * r1 + h1 * r0 + h2 * s4 + h3 * s3 + h4 * s2;
        let mut d2 = h0 * r2 + h1 * r1 + h2 * r0 + h3 * s4 + h4 * s3;
        let mut d3 = h0 * r3 + h1 * r2 + h2 * r1 + h3 * r0 + h4 * s4;
        let mut d4 = h0 * r4 + h1 * r3 + h2 * r2 + h3 * r1 + h4 * r0;

        let mut c = d0 >> 26;
        h0 = d0 & 0x03ff_ffff;
        d1 += c;
        c = d1 >> 26;
        h1 = d1 & 0x03ff_ffff;
        d2 += c;
        c = d2 >> 26;
        h2 = d2 & 0x03ff_ffff;
        d3 += c;
        c = d3 >> 26;
        h3 = d3 & 0x03ff_ffff;
        d4 += c;
        c = d4 >> 26;
        h4 = d4 & 0x03ff_ffff;
        h0 += c * 5;
        c = h0 >> 26;
        h0 &= 0x03ff_ffff;
        h1 += c;
    }

    // Final full reduction mod 2^130 - 5
    let mut c = h1 >> 26;
    h1 &= 0x03ff_ffff;
    h2 += c;
    c = h2 >> 26;
    h2 &= 0x03ff_ffff;
    h3 += c;
    c = h3 >> 26;
    h3 &= 0x03ff_ffff;
    h4 += c;
    c = h4 >> 26;
    h4 &= 0x03ff_ffff;
    h0 += c * 5;
    c = h0 >> 26;
    h0 &= 0x03ff_ffff;
    h1 += c;

    // Compute g = h + 5 - 2^130
    let mut g0 = h0.wrapping_add(5);
    c = g0 >> 26;
    g0 &= 0x03ff_ffff;
    let mut g1 = h1.wrapping_add(c);
    c = g1 >> 26;
    g1 &= 0x03ff_ffff;
    let mut g2 = h2.wrapping_add(c);
    c = g2 >> 26;
    g2 &= 0x03ff_ffff;
    let mut g3 = h3.wrapping_add(c);
    c = g3 >> 26;
    g3 &= 0x03ff_ffff;
    let g4 = h4.wrapping_add(c).wrapping_sub(1u64 << 26);

    // Select h if g4 underflowed (bit 63 == 1), otherwise select g
    let mask = (g4 >> 63).wrapping_sub(1);
    h0 = (h0 & !mask) | (g0 & mask);
    h1 = (h1 & !mask) | (g1 & mask);
    h2 = (h2 & !mask) | (g2 & mask);
    h3 = (h3 & !mask) | (g3 & mask);
    h4 = (h4 & !mask) | (g4 & mask);

    let f0 = ((h0) | (h1 << 26)) & 0xffff_ffff;
    let f1 = ((h1 >> 6) | (h2 << 20)) & 0xffff_ffff;
    let f2 = ((h2 >> 12) | (h3 << 14)) & 0xffff_ffff;
    let f3 = ((h3 >> 18) | (h4 << 8)) & 0xffff_ffff;

    let pad0 = u32::from_le_bytes(one_time_key[16..20].try_into().unwrap()) as u64;
    let pad1 = u32::from_le_bytes(one_time_key[20..24].try_into().unwrap()) as u64;
    let pad2 = u32::from_le_bytes(one_time_key[24..28].try_into().unwrap()) as u64;
    let pad3 = u32::from_le_bytes(one_time_key[28..32].try_into().unwrap()) as u64;

    let mut acc = f0 + pad0;
    let w0 = (acc & 0xffff_ffff) as u32;
    acc = f1 + pad1 + (acc >> 32);
    let w1 = (acc & 0xffff_ffff) as u32;
    acc = f2 + pad2 + (acc >> 32);
    let w2 = (acc & 0xffff_ffff) as u32;
    acc = f3 + pad3 + (acc >> 32);
    let w3 = (acc & 0xffff_ffff) as u32;

    let mut tag = [0u8; 16];
    tag[0..4].copy_from_slice(&w0.to_le_bytes());
    tag[4..8].copy_from_slice(&w1.to_le_bytes());
    tag[8..12].copy_from_slice(&w2.to_le_bytes());
    tag[12..16].copy_from_slice(&w3.to_le_bytes());
    tag
}

fn build_aead_mac_input(aad: &[u8], ciphertext: &[u8]) -> Vec<u8> {
    let pad16 = |len: usize| (16 - (len % 16)) % 16;
    let mut mac_data = Vec::with_capacity(
        aad.len() + pad16(aad.len()) + ciphertext.len() + pad16(ciphertext.len()) + 16,
    );
    mac_data.extend_from_slice(aad);
    mac_data.resize(mac_data.len() + pad16(aad.len()), 0);
    mac_data.extend_from_slice(ciphertext);
    mac_data.resize(mac_data.len() + pad16(ciphertext.len()), 0);
    mac_data.extend_from_slice(&(aad.len() as u64).to_le_bytes());
    mac_data.extend_from_slice(&(ciphertext.len() as u64).to_le_bytes());
    mac_data
}

fn split_xchacha_key_nonce(key: &[u8; 32], nonce24: &[u8; 24]) -> ([u8; 32], [u8; 12]) {
    let mut prefix16 = [0u8; 16];
    prefix16.copy_from_slice(&nonce24[..16]);
    let subkey = hchacha20(key, &prefix16);

    let mut chacha_nonce = [0u8; 12];
    chacha_nonce[4..12].copy_from_slice(&nonce24[16..24]);
    (subkey, chacha_nonce)
}

/// Encrypts `plaintext` with `XChaCha20-Poly1305` returning `(ciphertext, tag16)`.
pub fn xchacha20_poly1305_encrypt(
    key: &[u8; 32],
    nonce24: &[u8; 24],
    aad: &[u8],
    plaintext: &[u8],
) -> (Vec<u8>, [u8; 16]) {
    let (subkey, nonce12) = split_xchacha_key_nonce(key, nonce24);
    let block0 = chacha20_block(&subkey, 0, &nonce12);
    let mut otk = [0u8; 32];
    otk.copy_from_slice(&block0[..32]);

    let mut ciphertext = plaintext.to_vec();
    chacha20_xor(&subkey, 1, &nonce12, &mut ciphertext);

    let mac_input = build_aead_mac_input(aad, &ciphertext);
    let tag = poly1305_mac(&otk, &mac_input);
    (ciphertext, tag)
}

/// Verifies `tag16` in constant time and decrypts `ciphertext` using `XChaCha20-Poly1305`.
pub fn xchacha20_poly1305_decrypt(
    key: &[u8; 32],
    nonce24: &[u8; 24],
    aad: &[u8],
    ciphertext: &[u8],
    tag16: &[u8; 16],
) -> Result<Vec<u8>, SyncCryptoError> {
    let (subkey, nonce12) = split_xchacha_key_nonce(key, nonce24);
    let block0 = chacha20_block(&subkey, 0, &nonce12);
    let mut otk = [0u8; 32];
    otk.copy_from_slice(&block0[..32]);

    let mac_input = build_aead_mac_input(aad, ciphertext);
    let expected_tag = poly1305_mac(&otk, &mac_input);

    // Constant-time 16-byte tag check
    let mut diff = 0u8;
    for i in 0..16 {
        diff |= expected_tag[i] ^ tag16[i];
    }
    if diff != 0 {
        return Err(SyncCryptoError::AuthenticationFailed);
    }

    let mut plaintext = ciphertext.to_vec();
    chacha20_xor(&subkey, 1, &nonce12, &mut plaintext);
    Ok(plaintext)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xchacha20_poly1305_matches_ietf_cfrg_test_vector_and_rejects_tampering() {
        // Official test vector from draft-irtf-cfrg-xchacha Section A.3.1
        let key: [u8; 32] = [
            0x80, 0x81, 0x82, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x8a, 0x8b, 0x8c, 0x8d,
            0x8e, 0x8f, 0x90, 0x91, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9a, 0x9b,
            0x9c, 0x9d, 0x9e, 0x9f,
        ];
        let nonce: [u8; 24] = [
            0x40, 0x41, 0x42, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49, 0x4a, 0x4b, 0x4c, 0x4d,
            0x4e, 0x4f, 0x50, 0x51, 0x52, 0x53, 0x54, 0x55, 0x56, 0x57,
        ];
        let aad: [u8; 12] = [
            0x50, 0x51, 0x52, 0x53, 0xc0, 0xc1, 0xc2, 0xc3, 0xc4, 0xc5, 0xc6, 0xc7,
        ];
        let plaintext = b"Ladies and Gentlemen of the class of '99: If I could offer you only one tip for the future, sunscreen would be it.";

        let (ct, tag) = xchacha20_poly1305_encrypt(&key, &nonce, &aad, plaintext);
        let expected_tag: [u8; 16] = [
            0xc0, 0x87, 0x59, 0x24, 0xc1, 0xc7, 0x98, 0x79, 0x47, 0xde, 0xaf, 0xd8, 0x78, 0x0a,
            0xcf, 0x49,
        ];
        assert_eq!(tag, expected_tag);
        assert_eq!(&ct[..8], &[0xbd, 0x6d, 0x17, 0x9d, 0x3e, 0x83, 0xd4, 0x3b]);

        let recovered =
            xchacha20_poly1305_decrypt(&key, &nonce, &aad, &ct, &tag).expect("valid decrypt");
        assert_eq!(recovered, plaintext);

        let mut tampered = ct.clone();
        tampered[5] ^= 0x01;
        assert_eq!(
            xchacha20_poly1305_decrypt(&key, &nonce, &aad, &tampered, &tag),
            Err(SyncCryptoError::AuthenticationFailed)
        );
    }
}
