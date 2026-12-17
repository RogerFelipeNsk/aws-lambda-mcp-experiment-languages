//! Embedder de hashing do contrato (seção 4.4) e cosseno.

use crate::text::tokenize;

pub const EMBED_DIMS: usize = 256;

/// FNV-1a 32 bits sobre os bytes do token.
pub fn fnv1a32(token: &str) -> u32 {
    let mut h: u32 = 0x811c_9dc5;
    for b in token.bytes() {
        h ^= u32::from(b);
        h = h.wrapping_mul(0x0100_0193);
    }
    h
}

/// Posição e sinal de um token no vetor.
pub fn bucket(token: &str) -> (usize, i32) {
    let h = fnv1a32(token);
    let idx = (h % EMBED_DIMS as u32) as usize;
    let sign = if (h >> 31) == 1 { -1 } else { 1 };
    (idx, sign)
}

/// Vetor de inteiros (contagens com sinal) de 256 dimensões.
pub fn hash_embed(text: &str) -> Vec<i32> {
    let mut v = vec![0i32; EMBED_DIMS];
    for t in tokenize(text) {
        let (idx, sign) = bucket(&t);
        v[idx] += sign;
    }
    v
}

/// Mesmo vetor em f32 (inteiros pequenos são exatos em f32), formato das ports.
pub fn hash_embed_f32(text: &str) -> Vec<f32> {
    hash_embed(text).into_iter().map(|x| x as f32).collect()
}

/// Cosseno em f64; norma zero -> 0.
pub fn cosine(a: &[f32], b: &[f32]) -> f64 {
    let (mut dot, mut na, mut nb) = (0f64, 0f64, 0f64);
    for (x, y) in a.iter().zip(b.iter()) {
        let (x, y) = (f64::from(*x), f64::from(*y));
        dot += x * y;
        na += x * x;
        nb += y * y;
    }
    if na == 0.0 || nb == 0.0 {
        return 0.0;
    }
    dot / (na.sqrt() * nb.sqrt())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fnv_golden() {
        assert_eq!(fnv1a32("wireless"), 0x7735_b4f1);
        assert_eq!(fnv1a32("tent"), 0xaa13_4e60);
        assert_eq!(fnv1a32("a1"), 0x1c24_b8a7);
    }

    #[test]
    fn bucket_golden() {
        assert_eq!(bucket("wireless"), (241, 1));
        assert_eq!(bucket("tent"), (96, -1));
    }

    #[test]
    fn embed_accumulates_signed_counts() {
        let v = hash_embed("tent tent wireless the");
        assert_eq!(v.len(), EMBED_DIMS);
        assert_eq!(v[96], -2);
        assert_eq!(v[241], 1);
        assert_eq!(v.iter().map(|x| x.abs()).sum::<i32>(), 3);
    }

    #[test]
    fn cosine_basics() {
        assert_eq!(cosine(&[0.0, 0.0], &[1.0, 2.0]), 0.0);
        assert!((cosine(&[1.0, 0.0], &[1.0, 0.0]) - 1.0).abs() < 1e-12);
        assert!((cosine(&[1.0, 0.0], &[-1.0, 0.0]) + 1.0).abs() < 1e-12);
        assert!(cosine(&[1.0, 0.0], &[0.0, 1.0]).abs() < 1e-12);
    }
}
