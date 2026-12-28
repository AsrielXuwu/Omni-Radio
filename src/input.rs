// SPDX-License-Identifier: GPL-3.0-or-later
// Action command queue and gamepad power state (shortcuts are registered via host.actions()).
use std::collections::VecDeque;

#[derive(Default)]
pub struct Input {
    queue: VecDeque<(u32, u64)>,
    pub power: bool,
}

impl Input {
    pub fn push_command(&mut self, command: u32, now: u64) {
        if self.queue.len() < 32 {
            self.queue.push_back((command, now));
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
