// SPDX-License-Identifier: GPL-3.0-only
use super::{Error, Reader, Result};

struct Tree {
    first: [usize; 21],
    base: [usize; 21],
    count: [usize; 21],
    symbols: Vec<usize>,
}
impl Tree {
    fn read(bits: &mut Reader<'_>, alphabet: usize) -> Result<Self> {
        let mut width = bits.read(5)?;
        if !(1..=20).contains(&width) {
            return Err(Error::Format);
        }
        let mut lengths = Vec::with_capacity(alphabet);
        let mut tree = Self {
            first: [0; 21],
            base: [0; 21],
            count: [0; 21],
            symbols: Vec::new(),
        };
        for _ in 0..alphabet {
            while bits.read(1)? == 1 {
                width = bz_layout::adjust(width, bits.read(1)? != 0).ok_or(Error::Format)?;
            }
            lengths.push(width);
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
        // This profile requires a complete prefix code.
        if first != 1 << 21 {
            return Err(Error::Format);
        }
        Ok(tree)
    }
    fn symbol(&self, bits: &mut Reader<'_>) -> Result<usize> {
        let mut code = 0;
        for w in 1..=20 {
            code = code * 2 + bits.read(1)?;
            if let Some(i) = bz_prefix::index(code, self.first[w], self.count[w], self.base[w]) {
                return self.symbols.get(i).copied().ok_or(Error::Format);
            }
        }
        Err(Error::Format)
    }
}

pub(super) fn column(bits: &mut Reader<'_>, cap: usize) -> Result<Vec<u8>> {
    let groups = bits.read(16)?;
    let mut stack = Vec::new();
    for group in 0..16 {
        if groups & (0x8000 >> group) == 0 {
            continue;
        }
        let mask = bits.read(16)?;
        for i in 0..16 {
            if mask & (0x8000 >> i) != 0 {
                stack.push((group * 16 + i) as u8);
            }
        }
    }
    let trees = bits.read(3)?;
    let declared = bits.read(15)?;
    let selectors = bz_layout::stored(declared).ok_or(Error::Format)?;
    if !bz_layout::dimensions(stack.len(), trees, selectors) {
        return Err(Error::Format);
    }
    let mut order: Vec<u8> = (0..trees as u8).collect();
    let mut choices = Vec::with_capacity(selectors);
    for pos in 0..declared {
        let mut i = 0;
        while bits.read(1)? != 0 {
            i += 1;
            if i >= trees {
                return Err(Error::Format);
            }
        }
        if pos < selectors {
            choices.push(bz_mtf::promote(&mut order, i).ok_or(Error::Format)? as usize);
        }
    }
    let mut codes = Vec::with_capacity(trees);
    for _ in 0..trees {
        codes.push(Tree::read(bits, stack.len() + 2)?);
    }
    let mut result = Vec::new();
    let (mut run, mut unit) = (0, 1);
    for choice in choices {
        let tree = &codes[choice];
        for _ in 0..50 {
            let sym = tree.symbol(bits)?;
            if sym <= 1 {
                (run, unit) = bz_runs::extend(run, unit, sym == 1, cap - result.len())
                    .ok_or(Error::Format)?;
                continue;
            }
            if run > 0 {
                result.resize(result.len() + run, stack[0]);
                run = 0;
                unit = 1;
            }
            if sym == stack.len() + 1 {
                return Ok(result);
            }
            if result.len() == cap {
                return Err(Error::Format);
            }
            result.push(bz_mtf::promote(&mut stack, sym - 1).ok_or(Error::Format)?);
        }
    }
    Err(Error::Format)
}
