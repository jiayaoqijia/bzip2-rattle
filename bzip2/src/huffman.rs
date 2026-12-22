// SPDX-License-Identifier: GPL-3.0-only
use super::{Bits, Error, Result};

#[derive(Default)]
struct Tree {
    first: [usize; 21],
    base: [usize; 21],
    count: [usize; 21],
    symbols: Vec<usize>,
}
impl Tree {
    fn build(lengths: &[usize]) -> Result<Self> {
        let mut tree = Self::default();
        for &width in lengths {
            tree.count[width] += 1;
        }
        let (mut first, mut base) = (0, 0);
        for w in 1..=20 {
            tree.first[w] = first;
            tree.base[w] = base;
            (first, base) =
                bz_prefix::level(first, tree.count[w], base, 1 << w).ok_or(Error::Format)?;
            for (sym, &len) in lengths.iter().enumerate() {
                if len == w {
                    tree.symbols.push(sym);
                }
            }
        }
        // Only complete canonical codes are admitted.
        if first != 1 << 21 {
            return Err(Error::Format);
        }
        Ok(tree)
    }
}

// Each phase consumes one fixed field, even if its bits span several calls.
// A partially read field stays in Bits. A symbol may span many fields.
#[derive(Clone, Copy, Default)]
enum Phase {
    #[default]
    Groups,
    Mask,
    Trees,
    Declared,
    Unary,
    Width,
    Delta,
    Sign,
    Code,
}

#[derive(Default)]
pub(super) struct Column {
    phase: Phase,
    groups: usize,
    stack: Vec<u8>,
    trees: usize,
    declared: usize,
    retain: usize,
    rank: usize,
    order: Vec<u8>,
    choices: Vec<usize>,
    lengths: Vec<usize>,
    width: usize,
    codes: Vec<Tree>,
    ordinal: usize,
    selector: usize,
    code: usize,
    depth: usize,
    run: usize,
    weight: usize,
    data: Vec<u8>,
}

impl Column {
    /// Keep run digits across selector changes and flush before EOB.
    fn symbol(&mut self, sym: usize, cap: usize) -> Result<bool> {
        if sym <= 1 {
            (self.run, self.weight) =
                bz_runs::extend(self.run, self.weight, sym == 1, cap - self.data.len())
                    .ok_or(Error::Format)?;
            return Ok(false);
        }
        if self.run != 0 {
            self.data.resize(self.data.len() + self.run, self.stack[0]);
            self.run = 0;
            self.weight = 1;
        }
        if sym == self.stack.len() + 1 {
            return Ok(true);
        }
        if self.data.len() == cap {
            return Err(Error::Format);
        }
        self.data
            .push(bz_mtf::promote(&mut self.stack, sym - 1).ok_or(Error::Format)?);
        Ok(false)
    }

    pub(super) fn poll(
        &mut self,
        bits: &mut Bits,
        input: &[u8],
        pos: &mut usize,
        cap: usize,
    ) -> Result<Option<Vec<u8>>> {
        use Phase::*;
        loop {
            let n = match self.phase {
                Groups | Mask => 16,
                Trees => 3,
                Declared => 15,
                Width => 5,
                _ => 1,
            };
            let Some(v) = bits.read(input, pos, n)? else {
                return Ok(None);
            };
            match self.phase {
                Groups => {
                    self.groups = v;
                    self.phase = if v == 0 { Trees } else { Mask };
                }
                Mask => {
                    let group = (self.groups as u16).leading_zeros() as usize;
                    self.groups &= !(0x8000 >> group);
                    for i in 0..16 {
                        if v & (0x8000 >> i) != 0 {
                            self.stack.push((group * 16 + i) as u8);
                        }
                    }
                    if self.groups == 0 {
                        self.phase = Trees;
                    }
                }
                Trees => {
                    self.trees = v;
                    self.phase = Declared;
                }
                Declared => {
                    self.declared = v;
                    self.retain = bz_layout::stored(v).ok_or(Error::Format)?;
                    if !bz_layout::dimensions(self.stack.len(), self.trees, self.retain) {
                        return Err(Error::Format);
                    }
                    self.order = (0..self.trees as u8).collect();
                    self.choices.reserve_exact(self.retain);
                    self.phase = Unary;
                }
                Unary => {
                    self.rank =
                        bz_steps::unary(self.rank, self.trees, v != 0).ok_or(Error::Format)?;
                    if v == 0 {
                        if self.choices.len() < self.retain {
                            let i =
                                bz_mtf::promote(&mut self.order, self.rank).ok_or(Error::Format)?;
                            self.choices.push(i as usize);
                        }
                        self.rank = 0;
                        self.declared -= 1;
                        if self.declared == 0 {
                            self.phase = Width;
                        }
                    }
                }
                Width => {
                    if !(1..=20).contains(&v) {
                        return Err(Error::Format);
                    }
                    self.width = v;
                    self.phase = Delta;
                }
                Delta if v != 0 => self.phase = Sign,
                Sign => {
                    self.width = bz_layout::adjust(self.width, v != 0).ok_or(Error::Format)?;
                    self.phase = Delta;
                }
                Delta => {
                    self.lengths.push(self.width);
                    if self.lengths.len() == self.stack.len() + 2 {
                        self.codes.push(Tree::build(&self.lengths)?);
                        self.lengths.clear();
                        self.phase = if self.codes.len() == self.trees {
                            self.weight = 1;
                            self.selector =
                                bz_steps::group(0, self.choices.len()).ok_or(Error::Format)?;
                            Code
                        } else {
                            Width
                        };
                    }
                }
                Code => {
                    self.depth += 1;
                    self.code = self.code * 2 + v;
                    let tree = &self.codes[self.choices[self.selector]];
                    let w = self.depth;
                    if let Some(i) =
                        bz_prefix::index(self.code, tree.first[w], tree.count[w], tree.base[w])
                    {
                        let sym = *tree.symbols.get(i).ok_or(Error::Format)?;
                        if self.symbol(sym, cap)? {
                            return Ok(Some(std::mem::take(&mut self.data)));
                        }
                        self.code = 0;
                        self.depth = 0;
                        self.ordinal += 1;
                        // Reject a missing selector before consuming any
                        // part of the following symbol. EOB needs no successor.
                        self.selector = bz_steps::group(self.ordinal, self.choices.len())
                            .ok_or(Error::Format)?;
                    } else if w == 20 {
                        return Err(Error::Format);
                    }
                }
            }
        }
    }
}
