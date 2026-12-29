# Conversion compatibility

The source baseline is [Switchblade v0.1.3](https://github.com/anomalyco/switchblade/tree/v0.1.3/src/calc).
The converter first tries an exact source and target in the same family.
While the user is still typing, compatible target prefixes are checked
in source order. For example, `2 kg to m` selects milligrams although
`m` normally means metres. A connector such as `int` alone keeps the
default conversion visible. A partial connector followed by another
token does not complete a conversion.

Compound heights render centimetres rounded to one decimal and copy
the unit with the number. Their metre notes round the original value
to two decimals. Decimal powers of ten shift the original digits before
rounding, which preserves integer byte counts such as `1.001 TB to B`.
Nonzero values below the four-decimal display threshold can fall back
to scientific notation. Offline amounts follow the reference currency
precision, including whole forints and the rupiah prefix. Currency
copies omit grouping and symbols.

## Checks

Two isolated runs used the reference Linux control executable with
empty application and launcher profiles. One covered 193 non-crypto
queries from the conversion tests and additional probes. It exposed
33 differences, including large-byte rounding, partial unit aliases
and forms the original rejects. The other covered 576 source aliases,
target prefixes and boundary values. It exposed three equivalent
Hong Kong dollar rounding cases. The Rust conversion evaluator matched
both sets after correction.

The sets overlap on five queries. Of the 764 distinct queries, 60 were
already present in the shared answer fixture. The remaining 704 are in
[conversion-rows.tsv](../src/answers/conversion-rows.tsv). Each line
holds a query, title, displayed note and clipboard value. A single
dash following the query means there was no conversion row. Those
negative cases can still match other providers. These tests check
individual conversions, independent of overall launcher ranking.

Run `cargo test --locked --no-default-features answers::convert`
with the local Ohm toolchain. Crypto availability, cached live rates
and the choice of provider are separate from the offline conversion
fixtures.
