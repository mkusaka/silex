// Boundary products for the packed sort order, independent of the bit shifts.
use silex::search::rank_key;

#[test]
fn fields_saturate_and_round_trip() {
    let scores = [
        i64::MIN,
        -32769,
        -32768,
        -1,
        0,
        1,
        4095,
        4096,
        32767,
        32768,
        65535,
        65536,
        i64::MAX,
    ];
    for tier in [0, 1, 15, 16, 255] {
        for post in scores {
            for lex in scores {
                for health in scores {
                    for tie in [0, 1, 255, 256, 65535] {
                        let bytes = rank_key(tier, post, lex, health, tie).to_be_bytes();
                        let packed = u64::from_be_bytes(bytes);
                        let unpack = |unit: u64, range: u64| (packed / unit % range) as i64;
                        assert_eq!(unpack(1, 65536), i64::from(tie));
                        assert_eq!(unpack(65536, 4096), health.clamp(0, 4095));
                        assert_eq!(unpack(268435456, 65536), lex.clamp(0, 65535));
                        assert_eq!(
                            unpack(17592186044416, 65536) - 32768,
                            post.clamp(-32768, 32767)
                        );
                        assert_eq!(bytes[0] / 16, tier % 16);
                    }
                }
            }
        }
    }
}
