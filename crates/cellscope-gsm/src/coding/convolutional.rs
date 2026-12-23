//! The convolutional code of rate 1/2 that the control channels share
//! (TS 45.003 V19.0.0 §4.1.3 and §4.7; the same as for TCH/FS).

/// States of the encoder: the last four bits, u(k-1) in bit 0.
const STATES: usize = 1 << TAIL_BITS;

/// Zero bits at the end of each block, which return the encoder to state 0.
const TAIL_BITS: usize = 4;

/// G0 = 1 + D^3 + D^4 as a mask over u(k) (bit 0) to u(k-4) (bit 4).
const G0: usize = 0b11001;
/// G1 = 1 + D + D^3 + D^4.
const G1: usize = 0b11011;

/// Finds the most likely input u of the encoder (Viterbi decoding).
///
/// `coded` holds the reliabilities of two coded bits per input bit: positive
/// means 0, negative means 1, in any unit. `input` receives all of u, with the
/// four zero tail bits, and is half as long.
pub(super) fn decode(coded: &[f32], input: &mut [bool]) {
    debug_assert_eq!(coded.len(), 2 * input.len());
    // Best metric per state. The encoder starts with zeros (u(k) = 0 for
    // k < 0).
    let mut metrics = [f64::NEG_INFINITY; STATES];
    metrics[0] = 0.0;
    // Per step and state: u(k-4), the bit that the best way into the state
    // dropped, in bit `state`.
    let mut dropped: Vec<u16> = Vec::with_capacity(input.len());
    let tail_start = input.len().saturating_sub(TAIL_BITS);
    for (k, pair) in coded.as_chunks::<2>().0.iter().enumerate() {
        let mut next = [f64::NEG_INFINITY; STATES];
        let mut decisions = 0;
        let values = if k < tail_start { 0..2 } else { 0..1 };
        for (state, &metric) in metrics.iter().enumerate() {
            for bit in values.clone() {
                let window = state << 1 | bit;
                let agree = |generator: usize, soft: f32| {
                    let one = (window & generator).count_ones() % 2 == 1;
                    f64::from(if one { -soft } else { soft })
                };
                let metric = metric + agree(G0, pair[0]) + agree(G1, pair[1]);
                let target = window % STATES;
                if metric > next[target] {
                    next[target] = metric;
                    let mask = 1 << target;
                    decisions = decisions & !mask | if window >= STATES { mask } else { 0 };
                }
            }
        }
        metrics = next;
        dropped.push(decisions);
    }
    // Back from state 0, where the tail leads.
    let mut state = 0;
    for (bit, decisions) in input.iter_mut().zip(&dropped).rev() {
        *bit = state & 1 == 1;
        state = state >> 1 | usize::from(decisions >> state & 1) << (TAIL_BITS - 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The response to a single 1 is the pair of generators, read off the
    /// formulas in §4.1.3: c(2k) = u(k) + u(k-3) + u(k-4),
    /// c(2k+1) = u(k) + u(k-1) + u(k-3) + u(k-4).
    #[test]
    fn a_single_one_is_found_at_any_place() {
        let response = [1, 1, 0, 1, 0, 0, 1, 1, 1, 1];
        for place in 0..224 {
            let mut coded = [1.0; 456];
            for (c, one) in coded[2 * place..].iter_mut().zip(response) {
                *c = 1.0 - 2.0 * one as f32;
            }
            let mut input = [false; 228];
            decode(&coded, &mut input);
            assert_eq!(input, core::array::from_fn(|k| k == place));
        }
    }
}
