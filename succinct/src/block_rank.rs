use std::ops;

use crate::{bitvec::AlignedBitSlice, normalize_range, testcase};

use super::{Limb, block_cap};

const LIMBS_PER_BLOCK: usize = 8;
const BLOCKS_PER_SUPER: usize = 16;
const BLOCK_SIZE: usize = Limb::SIZE * LIMBS_PER_BLOCK;
pub(crate) const SUPER_BLOCK_SIZE: usize = BLOCK_SIZE * BLOCKS_PER_SUPER;

#[derive(Clone)]
pub(crate) struct BlockRank {
    super_blocks: Vec<SuperBlock>,
}

#[derive(Clone, Copy, Default)]
struct SuperBlock {
    /// Number of ones preceeding this superblock
    preceding_ones: usize,
    /// Prefix sum of ones within super-block
    blocks: [u16; BLOCKS_PER_SUPER],
}

impl BlockRank {
    pub(crate) fn from_bits(data: AlignedBitSlice) -> BlockRank {
        let capacity = block_cap(data.len(), SUPER_BLOCK_SIZE);
        let mut super_blocks = Vec::with_capacity(capacity);
        let mut chunks = data.chunks_exact(SUPER_BLOCK_SIZE);

        let mut preceding_ones = 0;
        while let Some(chunk) = chunks.next() {
            assert!(chunk.len().is_multiple_of(LIMBS_PER_BLOCK));
            super_blocks.push(compute_super_block(chunk.into(), &mut preceding_ones));
        }
        if let Some(remainder) = chunks.remainder() {
            super_blocks.push(compute_super_block(remainder, &mut preceding_ones));
        }

        BlockRank { super_blocks }
    }

    pub(crate) fn rank1(&self, range: &mut ops::Range<usize>) -> usize {
        assert!(BLOCK_SIZE.is_power_of_two());
        assert!(range.start == 0);

        let sb = range.end / SUPER_BLOCK_SIZE;
        testcase!(sb == 0);
        let block = range.end / BLOCK_SIZE % BLOCKS_PER_SUPER;
        testcase!(block == BLOCKS_PER_SUPER - 1);
        testcase!(range.end.is_multiple_of(SUPER_BLOCK_SIZE));
        testcase!(
            range.end.is_multiple_of(BLOCK_SIZE) && !range.end.is_multiple_of(SUPER_BLOCK_SIZE)
        );
        testcase!(range.end / BLOCK_SIZE == range.start / BLOCK_SIZE);
        range.start = range.end & !(BLOCK_SIZE - 1);

        let sb = &self.super_blocks[sb];
        testcase!(sb.preceding_ones == 0);
        let block = sb.blocks[block];
        testcase!(block == 0);
        sb.preceding_ones + block as usize
    }

    pub(crate) fn select1(
        &self,
        sb_range: impl ops::RangeBounds<usize>,
        rank: &mut usize,
    ) -> usize {
        let sb_range = normalize_range(sb_range, 0..self.super_blocks.len());
        let sb = self.select1_superblock(sb_range.clone(), rank);
        testcase!(*rank == 0);
        let block = self.select1_block(sb, rank);
        debug_assert!(*rank <= BLOCK_SIZE);
        sb * SUPER_BLOCK_SIZE + block * BLOCK_SIZE
    }

    fn select1_superblock(&self, sb_range: ops::Range<usize>, rank: &mut usize) -> usize {
        let mut cur = sb_range.start;
        let mut step = sb_range.end - sb_range.start;
        if step == 0 {
            *rank -= self.super_blocks[cur].preceding_ones;
            return cur;
        }

        // binary search for coarse location
        while step > 8 {
            step /= 2;
            let mid = cur + step;
            if self.super_blocks[mid].preceding_ones <= *rank {
                cur = mid;
            }
        }
        testcase!(cur == sb_range.start);

        for (idx, sb) in self.super_blocks.iter().enumerate().skip(cur) {
            if sb.preceding_ones <= *rank {
                cur = idx;
            } else {
                break;
            }
        }
        assert!(cur <= sb_range.end);
        testcase!(cur == sb_range.end);
        *rank -= self.super_blocks[cur].preceding_ones;

        cur
    }

    fn select1_block(&self, sb: usize, rank: &mut usize) -> usize {
        let sb = &self.super_blocks[sb];
        let mut found = (0, 0);
        for (idx, &block_rank) in sb.blocks.iter().enumerate() {
            let block_rank = block_rank as usize;
            if block_rank <= *rank {
                testcase!(block_rank == *rank);
                if found.1 != block_rank {
                    found = (idx, block_rank);
                }
            } else {
                break;
            }
        }
        let (block_idx, block_rank) = found;
        *rank -= block_rank;
        testcase!(block_idx == 0);
        testcase!(block_idx == BLOCKS_PER_SUPER - 1);
        block_idx
    }
}

fn compute_super_block(chunk: AlignedBitSlice, preceding_ones: &mut usize) -> SuperBlock {
    let mut sum = 0;
    let block_sums = prefix_sum_blocks(chunk, &mut sum);
    let mut blocks = [0; BLOCKS_PER_SUPER];
    let filled = block_sums.len();
    testcase!(filled < blocks.len());
    for (slot, ones) in blocks.iter_mut().zip(block_sums) {
        *slot = ones as u16;
    }
    for slot in blocks[filled..].iter_mut() {
        *slot = sum as u16;
    }
    let ones = *preceding_ones;
    *preceding_ones += sum;
    SuperBlock {
        preceding_ones: ones,
        blocks,
    }
}

fn prefix_sum_blocks(
    chunk: AlignedBitSlice,
    running_sum: &mut usize,
) -> impl ExactSizeIterator<Item = usize> {
    chunk
        .chunks(BLOCK_SIZE)
        .map(|block| block.count1())
        .map(|block| {
            // collect sum _before_ the block
            let sum = *running_sum;
            *running_sum += block;
            sum
        })
}
