//! The mark of the app: a square spiral. Lines and the space between them are equally wide, so at the right size every edge lies
//! on a pixel.

/// How many lines and spaces fit side by side. Small ones have fewer turns, or nothing could be told apart.
pub fn cells(pixels: f32) -> u8 {
    if pixels >= 48.0 {
        12
    } else {
        8
    }
}
/// Left, top, width and height of each line, from the outside in, counted in cells.
pub fn lines(cells: u8) -> Vec<[u8; 4]> {
    let n = cells;
    let mut v = vec![[0, n - 1, n, 1], [0, 0, 1, n]];
    let mut a = 0;
    loop {
        v.push([a, a, n - 2 * a, 1]);
        if n - 2 * a <= 4 {
            v.push([n - a - 1, a, 1, n / 2 - a]);
            return v;
        }
        v.push([n - a - 1, a, 1, n - 2 - 2 * a]);
        v.push([a + 2, n - 3 - a, n - 2 - 2 * a, 1]);
        v.push([a + 2, a + 2, 1, n - 4 - 2 * a]);
        a += 2;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn drawn(n: u8) -> Vec<String> {
        let on = |x: u8, y: u8| lines(n).iter().any(|l| (l[0]..l[0] + l[2]).contains(&x) && (l[1]..l[1] + l[3]).contains(&y));
        (0..n).map(|y| (0..n).map(|x| if on(x, y) { '#' } else { '.' }).collect()).collect()
    }
    #[test]
    fn a_spiral_that_never_touches_itself() {
        assert_eq!(drawn(8), ["########", "#......#", "#.####.#", "#.#..#.#", "#.#....#", "#.######", "#.......", "########"]);
        let big = drawn(12);
        assert_eq!((big[4].as_str(), big[5].as_str(), big[6].as_str()), ("#.#.####.#.#", "#.#.#..#.#.#", "#.#.#....#.#"));
        assert_eq!(big[11], "#".repeat(12), "the last line is as wide as the whole");
        assert_eq!((cells(16.0), cells(256.0)), (8, 12));
    }
}
