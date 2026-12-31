//! Unlit RGBA tables shared by the frame-and-bars viewer and preview.

/// IDs 1..=5 are the frame, three bars in increasing width and the base.
pub(crate) fn colors() -> [[[u8; 4]; 256]; 2] {
    [
        [
            [18, 126, 145, 255],
            [255, 184, 51, 255],
            [234, 78, 92, 255],
            [79, 213, 158, 255],
            [43, 61, 87, 255],
        ],
        [
            [207, 90, 62, 255],
            [121, 81, 211, 255],
            [53, 181, 226, 255],
            [255, 204, 78, 255],
            [79, 54, 96, 255],
        ],
    ]
    .map(|fixture| {
        let mut table = [[0; 4]; 256];
        table[1..=5].copy_from_slice(&fixture);
        table
    })
}
