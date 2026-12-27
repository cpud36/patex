use crate::bitvec::AlignedBitSlice;

use super::{block_cap, testcase};

/// This size is independent from the limb size.
/// We store precomputed `select1` with this stride.
/// Sadly, these can be miles apart, if there is a long run of 0s.
/// So there is a balance between memory usage and select1 query performance.
const SELECT_BLOCK_SIZE: usize = 8192;

#[derive(Clone, Debug)]
pub(crate) struct BlockSelect {
    blocks: Vec<Block>,
}

#[derive(Clone, Copy, Default, Debug)]
struct Block {
    /// Index of the block in block_rank strucutre
    ///
    /// It should contain the 1-bit with rank equal to this block idx.
    block_index_1: usize,
}

impl BlockSelect {
    pub(crate) fn from_bits(
        data: AlignedBitSlice,
        count1: usize,
        block_size: usize,
    ) -> BlockSelect {
        assert!(block_size.is_power_of_two());
        testcase!(count1 == 0);
        let capacity = block_cap(count1, SELECT_BLOCK_SIZE) + 1;
        let mut blocks = Vec::with_capacity(capacity);

        let mut total_ones = 0;
        blocks.push(Block { block_index_1: 0 });
        for (index, limb) in data.limbs_indices() {
            let ones = limb.count1();
            if total_ones / SELECT_BLOCK_SIZE != (total_ones + ones) / SELECT_BLOCK_SIZE {
                let rank = SELECT_BLOCK_SIZE - (total_ones % SELECT_BLOCK_SIZE);
                let limb_index = if rank < ones {
                    limb.select1(rank)
                } else {
                    ones
                };
                blocks.push(Block {
                    block_index_1: (index + limb_index) / block_size,
                });
            }

            total_ones += ones;
        }
        testcase!(total_ones.is_multiple_of(SELECT_BLOCK_SIZE));
        if total_ones / SELECT_BLOCK_SIZE == blocks.len() - 1 {
            blocks.push(Block {
                block_index_1: data.len() / block_size,
            });
        }
        debug_assert!(total_ones == count1);
        BlockSelect { blocks }
    }

    pub(crate) fn select1_block_range(&self, rank: usize) -> std::ops::Range<usize> {
        let block = rank / SELECT_BLOCK_SIZE;
        testcase!(block == 0);
        testcase!(rank % SELECT_BLOCK_SIZE == 0);
        let start = self.blocks[block].block_index_1;
        let end = self.blocks[block + 1].block_index_1;
        testcase!(block + 1 == self.blocks.len() - 1);
        assert!(start <= end, "invalid range {start}..{end} for rank={rank}",);
        start..end
    }
}
