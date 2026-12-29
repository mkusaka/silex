# Bounded clipboard retention check

Run `python3 proofs/retention.py` from the repository root. The script uses the Python standard library and synthetic rows. It checks a translation of the Rust scan against a separate specification that removes the unaffordable suffix of the unpinned entries. A source guard fails when the body of `History::prune` changes, so a maintainer can review the translation. The script does not execute Rust or verify the calculation of an individual clip's cost. [Rust integration tests](../tests/history_properties.rs) exercise the implementation directly.

After expiry filtering, every pin and the first surviving row stay. A pin can occupy that first position, in which case the first unpinned clip receives no exception. The remaining unpinned entries keep their original order and stop at the first exceeded limit. A smaller clip later in history cannot fill a gap. Comparing indexed rows catches reordered or lost duplicates. Running retention twice must preserve the same rows. Increasing the count or byte allowance at fixed age must preserve all previously kept rows.

## Bounds and observed results

The check passed for all 9,331 ordered histories of length zero through five over the following six kinds, with repetition. Current time is 10 and maximum age is 5 in this group.

| Pin | Timestamp | Abstract cost |
| --- | ---: | ---: |
| Yes | 0 | u64::MAX |
| No | 5 | 1 |
| No | 6 | 1 |
| No | 10 | 2 |
| No | 11 | 3 |
| No | 9 | u64::MAX |

Five count caps (1, 2, 3, 4, 0) and seven byte caps (1, 2, 3, 4, u64::MAX − 1, u64::MAX, 0) give **326,585 cases**. Zero disables a cap. Because addition saturates, u64::MAX also imposes no byte limit. The maximum abstract cost exercises saturation beyond typical on-disk records.

A separate **343 cases** enumerate all triples of current time, entry timestamp and age from i64::MIN, i64::MIN + 1, −1, 0, 1, i64::MAX − 1 and i64::MAX. Each uses one ordinary row of cost 1 followed by a pin of maximum cost at the same timestamp, with both caps set to 1. Comparing the scan's saturating subtraction to an unbounded integer cutoff checks boundary handling and disabled expiry. These finite results do not establish correctness for arbitrary histories.
