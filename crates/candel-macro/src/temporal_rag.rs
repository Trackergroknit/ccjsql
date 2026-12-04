// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

//! Zero-Lookahead Candle-Pinned Temporal Vector RAG (`TF-IDF` + 32-dim hashed semantic &
//! microstructure regime embeddings with strict `doc.published_ts_ns <= pinned_timestamp_ns`
//! temporal gating).

use crate::filings_onchain::{
    clean_ticker, compute_bar_returns_and_sigma, is_crypto_symbol, locate_primary_spike_bar,
    PitCorpusRecord,
};
use crate::{TemporalRagCitationDto, TemporalRagExplainDto};
use candel_core::Candle;
use std::collections::BTreeMap;

const EMBED_DIM: usize = 32;
const MAX_CITATIONS: usize = 4;

/// Executes zero-lookahead candle-pinned Temporal Vector RAG over the point-in-time corpus.
///
/// - If `query_bar_index` is `Some(idx)`, clamps `idx` to `0..candles.len()`.
/// - If `None`, automatically pins the most dramatic historical candle spike
///   (maximum $|r_i| / \sigma$ across the first `80%` of `candles`).
/// - Strictly counts and discards every corpus document with
///   `doc.published_ts_ns > pinned_timestamp_ns` (`future_docs_masked`) BEFORE IDF computation,
///   embedding normalization, cosine scoring, and causal synthesis.
pub(crate) fn run_temporal_vector_rag(
    symbol: &str,
    candles: &[Candle],
    corpus: &[PitCorpusRecord],
    query_bar_index: Option<usize>,
    rag_query: &str,
) -> TemporalRagExplainDto {
    let (returns, sigma, avg_vol) = compute_bar_returns_and_sigma(candles);
    let pinned_bar_index = match query_bar_index {
        Some(idx) => idx.min(candles.len() - 1),
        None => locate_primary_spike_bar(candles, &returns, sigma),
    };

    let pinned_bar = &candles[pinned_bar_index];
    let pinned_timestamp_ns = pinned_bar.timestamp_ns;
    let bar_ret = returns[pinned_bar_index];
    let bar_return_pct = bar_ret * 100.0;
    let bar_sigma_z = bar_ret / sigma;
    let vol_surge = (pinned_bar.volume.to_f64().max(0.0) / avg_vol).clamp(0.25, 8.0);

    // HARD ZERO-LOOKAHEAD TEMPORAL GATE:
    // Discard all documents published strictly after the pinned candle's timestamp.
    let mut future_docs_masked = 0usize;
    let mut surviving_docs: Vec<&PitCorpusRecord> = Vec::with_capacity(corpus.len());
    for doc in corpus {
        if doc.published_ts_ns > pinned_timestamp_ns {
            future_docs_masked += 1;
        } else {
            surviving_docs.push(doc);
        }
    }

    // Tokenize surviving causal documents ONLY (zero lookahead even in IDF statistics!)
    let doc_tokens: Vec<Vec<String>> = surviving_docs
        .iter()
        .map(|doc| {
            let combined = format!("{} {} {}", doc.source_tag, doc.headline, doc.excerpt);
            tokenize(&combined)
        })
        .collect();

    let idf_map = compute_causal_idf(&doc_tokens);

    // Build query tokens: combine user `rag_query` with asset/regime anchor terms
    let is_crypto = is_crypto_symbol(symbol);
    let ticker = clean_ticker(symbol);
    let default_regime_terms = match (is_crypto, bar_ret >= 0.0) {
        (true, true) => {
            "hyperliquid whale squeeze liquidation open interest funding inflow liquidity"
        }
        (true, false) => {
            "hyperliquid cascade deleveraging liquidation open interest funding outflow"
        }
        (false, true) => "sec 10-q 8-k revenue margin surprise buyback institutional 13f fomc cpi",
        (false, false) => {
            "sec 10-q 8-k form 4 disposition supply guidance tightening fomc cpi yields"
        }
    };
    let effective_query_text = if rag_query.trim().is_empty() {
        format!("{ticker} {default_regime_terms}")
    } else {
        format!("{} {} {}", rag_query.trim(), ticker, default_regime_terms)
    };
    let query_tokens = tokenize(&effective_query_text);

    let query_vec = embed_vector(
        &query_tokens,
        &idf_map,
        bar_ret >= 0.0,
        bar_sigma_z.abs(),
        vol_surge,
        1.0,
    );

    // Score each surviving causal document via L2-normalized cosine similarity in [0.0, 1.0]
    let span_ns = (pinned_timestamp_ns - candles[0].timestamp_ns).max(1) as f64;
    let mut scored: Vec<(f64, &PitCorpusRecord)> = surviving_docs
        .iter()
        .zip(doc_tokens.iter())
        .map(|(doc, tokens)| {
            let recency =
                1.0 - (((pinned_timestamp_ns - doc.published_ts_ns).max(0) as f64) / span_ns);
            let recency_weight = (0.35 + 0.65 * recency.clamp(0.0, 1.0)).clamp(0.35, 1.0);
            let doc_vec = embed_vector(
                tokens,
                &idf_map,
                doc.sentiment_score >= 0.0,
                doc.impact_zscore,
                1.0 + doc.impact_zscore * 0.35,
                recency_weight,
            );
            let sim = cosine_similarity_l2(&query_vec, &doc_vec);
            (sim, *doc)
        })
        .collect();

    scored.sort_by(|a, b| {
        b.0.total_cmp(&a.0)
            .then_with(|| b.1.published_ts_ns.cmp(&a.1.published_ts_ns))
            .then_with(|| a.1.doc_id.cmp(&b.1.doc_id))
    });

    let citations: Vec<TemporalRagCitationDto> = scored
        .iter()
        .take(MAX_CITATIONS)
        .map(|(sim, doc)| TemporalRagCitationDto {
            doc_id: doc.doc_id.clone(),
            source_tag: doc.source_tag.clone(),
            published_ts_ns: doc.published_ts_ns,
            cosine_similarity: *sim,
            excerpt: doc.excerpt.clone(),
        })
        .collect();

    let synthesis = build_causal_synthesis(
        symbol,
        pinned_bar_index,
        bar_return_pct,
        bar_sigma_z,
        vol_surge,
        surviving_docs.len(),
        future_docs_masked,
        rag_query,
        &citations,
    );

    TemporalRagExplainDto {
        pinned_bar_index,
        pinned_timestamp_ns,
        bar_return_pct,
        bar_sigma_z,
        future_docs_masked,
        synthesis,
        citations,
    }
}

fn tokenize(text: &str) -> Vec<String> {
    const STOP_WORDS: [&str; 14] = [
        "the", "and", "for", "with", "from", "that", "this", "into", "over", "were", "was", "near",
        "across", "around",
    ];

    text.to_ascii_lowercase()
        .split(|ch: char| !ch.is_ascii_alphanumeric() && ch != '-')
        .map(|tok| tok.trim_matches('-'))
        .filter(|tok| tok.len() >= 2 && !STOP_WORDS.contains(tok))
        .map(ToOwned::to_owned)
        .collect()
}

fn compute_causal_idf(doc_tokens: &[Vec<String>]) -> BTreeMap<String, f64> {
    let n_docs = doc_tokens.len() as f64;
    let mut df_counts: BTreeMap<String, usize> = BTreeMap::new();

    for tokens in doc_tokens {
        let mut unique_in_doc: Vec<&str> = tokens.iter().map(String::as_str).collect();
        unique_in_doc.sort_unstable();
        unique_in_doc.dedup();
        for tok in unique_in_doc {
            *df_counts.entry(tok.to_string()).or_insert(0) += 1;
        }
    }

    let mut idf = BTreeMap::new();
    for (term, df) in df_counts {
        let val = ((1.0 + n_docs) / (1.0 + (df as f64))).ln() + 1.0;
        idf.insert(term, val);
    }
    idf
}

/// Maps TF-IDF lexical weights + domain concept clusters + bar regime microstructure into a
/// non-negative 32-dimensional vector, then L2-normalizes to unit Euclidean norm.
fn embed_vector(
    tokens: &[String],
    idf_map: &BTreeMap<String, f64>,
    is_bullish_regime: bool,
    sigma_mag: f64,
    vol_surge: f64,
    recency_weight: f64,
) -> [f64; EMBED_DIM] {
    let mut vec = [0.0_f64; EMBED_DIM];

    // Dimensions 0..23: 24-bucket deterministic FNV-1a + SplitMix64 TF-IDF semantic hash space
    if !tokens.is_empty() {
        let mut tf_counts: BTreeMap<&str, usize> = BTreeMap::new();
        for t in tokens {
            *tf_counts.entry(t.as_str()).or_insert(0) += 1;
        }
        let inv_len = 1.0 / (tokens.len() as f64);

        for (term, count) in tf_counts {
            let tf = (count as f64) * inv_len;
            let idf = idf_map.get(term).copied().unwrap_or(1.35);
            let weight = tf * idf;

            let h1 = fnv1a_64(term.as_bytes());
            let h2 = splitmix64(h1);
            let bucket1 = (h1 as usize) % 24;
            let bucket2 = (h2 as usize) % 24;
            vec[bucket1] += weight;
            vec[bucket2] += 0.45 * weight;

            // Dimensions 24..27: Domain semantic concept clusters
            if matches!(
                term,
                "10-q" | "8-k" | "xbrl" | "revenue" | "margin" | "guidance" | "earnings"
            ) {
                vec[24] += 0.85 * weight;
            }
            if matches!(
                term,
                "13f" | "form" | "insider" | "institutional" | "pod" | "buyback"
            ) {
                vec[25] += 0.85 * weight;
            }
            if matches!(
                term,
                "hyperliquid"
                    | "whale"
                    | "liquidation"
                    | "oi"
                    | "open"
                    | "funding"
                    | "perp"
                    | "inflow"
            ) {
                vec[26] += 0.85 * weight;
            }
            if matches!(
                term,
                "fomc" | "cpi" | "fed" | "liquidity" | "sofr" | "treasury" | "yield" | "yields"
            ) {
                vec[27] += 0.85 * weight;
            }
        }
    }

    // Dimensions 28..31: Quantitative bar-regime & temporal proximity alignment
    if is_bullish_regime {
        vec[28] = 0.55;
        vec[29] = 0.08;
    } else {
        vec[28] = 0.08;
        vec[29] = 0.55;
    }
    vec[30] = (sigma_mag.min(4.5) / 4.5) * 0.50 + (vol_surge.min(4.0) / 4.0) * 0.25;
    vec[31] = recency_weight.clamp(0.0, 1.0) * 0.60;

    l2_normalize(&mut vec);
    vec
}

#[inline]
fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

#[inline]
fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

#[inline]
fn l2_normalize(vec: &mut [f64; EMBED_DIM]) {
    let norm_sq: f64 = vec.iter().map(|v| v * v).sum();
    if norm_sq > 1e-18 {
        let inv_norm = 1.0 / norm_sq.sqrt();
        for v in vec.iter_mut() {
            *v *= inv_norm;
        }
    } else {
        vec[0] = 1.0;
    }
}

#[inline]
fn cosine_similarity_l2(a: &[f64; EMBED_DIM], b: &[f64; EMBED_DIM]) -> f64 {
    let dot: f64 = a.iter().zip(b.iter()).map(|(x, y)| x * y).sum();
    dot.clamp(0.0, 1.0)
}

#[allow(clippy::too_many_arguments)]
fn build_causal_synthesis(
    symbol: &str,
    pinned_bar_index: usize,
    bar_return_pct: f64,
    bar_sigma_z: f64,
    vol_surge: f64,
    causal_count: usize,
    future_docs_masked: usize,
    rag_query: &str,
    citations: &[TemporalRagCitationDto],
) -> String {
    let move_verb = if bar_return_pct >= 0.0 {
        "rallied"
    } else {
        "sold off"
    };
    let query_clause = if rag_query.trim().is_empty() {
        String::new()
    } else {
        format!(" for query \"{}\"", rag_query.trim())
    };

    match citations.first() {
        Some(lead) => {
            let runner_up = citations
                .get(1)
                .map(|c| {
                    format!(
                        ", corroborated by {} ({}, cos {:.2})",
                        c.source_tag, c.doc_id, c.cosine_similarity
                    )
                })
                .unwrap_or_default();
            format!(
                "{symbol} bar #{pinned_bar_index} {move_verb} {bar_return_pct:+.2}% ({bar_sigma_z:+.2}σ on {vol_surge:.2}x volume){query_clause}. \
                 Zero-lookahead Temporal RAG evaluated {causal_count} causal point-in-time disclosures and masked {future_docs_masked} post-bar future documents: \
                 primary driver {} ({}, cos {:.2}) — {}{runner_up}.",
                lead.source_tag, lead.doc_id, lead.cosine_similarity, lead.excerpt
            )
        }
        None => format!(
            "{symbol} bar #{pinned_bar_index} {move_verb} {bar_return_pct:+.2}% ({bar_sigma_z:+.2}σ){query_clause}; \
             {future_docs_masked} post-bar documents were masked by the zero-lookahead temporal gate with 0 prior disclosures available."
        ),
    }
}
