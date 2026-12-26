const Q: [u16; 16] = [1, 4, 16, 64, 128, 256, 512, 768, 1024, 1536, 2048, 3072, 4096, 6144, 8192, 16383];
#[test]
fn a_red_share_rounds_up_to_a_limit_at_most_an_eighth_above_it() {
    for share in 1..0x4000_u16 {
        let limit = u64::from(*Q.iter().find(|&&q| q >= share).unwrap());
        let share = u64::from(share);
        assert!(limit >= share, "{share} rounds down to {limit}");
        assert!(limit <= 8 || 8 * (limit - share) < share, "{share} rounds up to {limit}");
    }
}
