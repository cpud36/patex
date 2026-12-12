use std::ops;

use crate::succinct::testcase;

use super::{BitVec, Limb, block_cap};

const LIMBS_PER_BLOCK: usize = 8;
const BLOCKS_PER_SUPER: usize = 16;
const BLOCK_SIZE: usize = Limb::SIZE * LIMBS_PER_BLOCK;
const SUPER_BLOCK_SIZE: usize = BLOCK_SIZE * BLOCKS_PER_SUPER;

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
    pub(crate) fn from_bits(data: &BitVec) -> BlockRank {
        let capacity = block_cap(data.len(), SUPER_BLOCK_SIZE);
        let mut super_blocks = Vec::with_capacity(capacity);
        let mut chunks = data.chunks_exact(SUPER_BLOCK_SIZE);

        let mut preceding_ones = 0;
        while let Some(chunk) = chunks.next() {
            assert!(chunk.len().is_multiple_of(LIMBS_PER_BLOCK));
            super_blocks.push(compute_super_block(chunk, &mut preceding_ones));
        }
        if !chunks.remainder().is_empty() {
            super_blocks.push(compute_super_block(chunks.remainder(), &mut preceding_ones));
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
}

fn compute_super_block(chunk: &[Limb], preceding_ones: &mut usize) -> SuperBlock {
    let mut sum = 0;
    let block_sums = prefix_sum_blocks(chunk, &mut sum);
    let mut blocks = [0; BLOCKS_PER_SUPER];
    testcase!(block_sums.len() < blocks.len());
    for (slot, ones) in blocks.iter_mut().zip(block_sums) {
        *slot = ones as u16;
    }
    let ones = *preceding_ones;
    *preceding_ones += sum;
    SuperBlock {
        preceding_ones: ones,
        blocks,
    }
}

fn prefix_sum_blocks(
    chunk: &[Limb],
    running_sum: &mut usize,
) -> impl ExactSizeIterator<Item = usize> {
    chunk
        .chunks(LIMBS_PER_BLOCK)
        .map(|block| count_ones_in_block(block))
        .map(|block| {
            // collect sum _before_ the block
            let sum = *running_sum;
            *running_sum += block;
            sum
        })
}

fn count_ones_in_block(block: &[Limb]) -> usize {
    block.iter().map(|limb| limb.count1()).sum()
}
