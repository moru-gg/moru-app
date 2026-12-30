/// What `text` looks like in the program, and the other way round. It keeps nobody out who looks for it: only those don't
/// find it who go through programs in search of anything that reads like a key.
pub fn masked(text: &[u8]) -> Vec<u8> {
    let mut pad = text.len() as u8;
    let mask = |byte| {
        pad = pad.wrapping_mul(5).wrapping_add(0xa7);
        byte ^ pad
    };
    text.iter().copied().map(mask).collect()
}
