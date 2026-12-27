// SPDX-License-Identifier: GPL-3.0-or-later
// Track transport shortcuts other than Prev/Next (Prev/Next live in src/skip.rs).
use std::collections::VecDeque;
#[derive(Default)]
pub struct Input {
    keys: [bool; 3],
    queue: VecDeque<(u32, u64)>,
    pub power: bool,
}
impl Input {
    fn push(&mut self, command: u32, now: u64) {
        if self.queue.len() < 32 {
            self.queue.push_back((command, now));
        }
    }
    pub fn keys(&mut self, held: &[u8], now: u64) {
        let ctrl = [0x11, 0xa2, 0xa3].iter().any(|v| held.contains(v));
        let shift = [0x10, 0xa0, 0xa1].iter().any(|v| held.contains(v));
        let alt = [0x12, 0xa4, 0xa5].iter().any(|v| held.contains(v));
        for (i, (key, command)) in [(b'K', 3), (b'H', 6), (b'P', 7)]
            .into_iter()
            .enumerate()
        {
            let down = held.contains(&key)
                && match command {
                    3 => ctrl && alt,
                    _ => ctrl && shift,
                };
            if down && !self.keys[i] {
                self.push(command, now);
            }
            self.keys[i] = down;
        }
    }
    pub fn pad(&mut self, buttons: u32) {
        // PengVIn GameInput: A=bit 2 (power toggle).
        self.power = buttons & (1 << 2) != 0;
    }
    pub fn drain(&mut self, now: u64, eligible: bool) -> Vec<u32> {
        self.queue
            .drain(..)
            .filter_map(|(command, at)| {
                (eligible && now >= at && now - at <= 250_000_000).then_some(command)
            })
            .collect()
    }
}
