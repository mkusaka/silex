//! Switchblade v0.1.3 widgets/rates.blood. The export is USD per unit.
//! Silex stores fiat units per USD and crypto USD per coin.
use super::{Files, Result, json};
use std::collections::{BTreeMap, BTreeSet};

pub(super) const FIAT: &str = "cache/fiat.json";
pub(super) const CRYPTO: &str = "cache/crypto.json";
const BAD: &str = "Unsupported or malformed share/rates-cache.tsv";

fn epoch(raw: &str) -> Result<i64> {
    raw.parse::<i64>()
        .ok()
        .filter(|v| (0..=253_402_300_799).contains(v))
        .ok_or_else(|| BAD.into())
}
fn amount(raw: &str) -> Result<f64> {
    raw.parse::<f64>()
        .ok()
        .filter(|v| *v == 0. || (1e-12..=1e12).contains(v))
        .ok_or_else(|| BAD.into())
}

pub(super) fn translate(raw: &str, files: &mut Files) -> Result<()> {
    let mut lines = raw.lines();
    if raw.len() > 512 * 1024 || lines.next() != Some("SWITCHBLADE_RATES_V1") {
        return Err(BAD.into());
    }
    let mut fiat = BTreeMap::new();
    let mut crypto = BTreeMap::new();
    let mut seen = BTreeSet::new();
    let mut fiat_time = None;
    let mut crypto_meta = false;
    for line in lines.filter(|line| !line.is_empty()) {
        let fields = line.split('\t').take(5).collect::<Vec<_>>();
        match fields.as_slice() {
            ["FIAT_META", day, fetched, attempt] if fiat_time.is_none() => {
                let as_of = epoch(day)?
                    .checked_mul(86400)
                    .filter(|t| *t <= 253_402_300_799)
                    .ok_or(BAD)?;
                fiat_time = Some((as_of, epoch(fetched)?));
                epoch(attempt)?;
            }
            ["CRYPTO_META", fetched, attempt] if !crypto_meta => {
                epoch(fetched)?;
                epoch(attempt)?;
                crypto_meta = true;
            }
            ["F", code, raw] => {
                let usd = amount(raw)?;
                if code.len() != 3
                    || !code.bytes().all(|b| b.is_ascii_uppercase())
                    || usd == 0.
                    || (*code == "USD" && usd != 1.)
                    || fiat.len() >= 256
                    || fiat.insert(*code, usd.recip()).is_some()
                {
                    return Err(BAD.into());
                }
            }
            ["C", code, raw] | ["C", code, raw, _] => {
                if !crate::online::quotes::crypto(code) || !seen.insert(*code) {
                    return Err(BAD.into());
                }
                let price = amount(raw)?;
                // Three-column records and unavailable prices have no
                // trustworthy observation time. Keep only the source row.
                let fetched = fields.get(3).map(|s| epoch(s)).transpose()?.unwrap_or(0);
                if price > 0. && fetched > 0 {
                    crypto.insert(*code, json!({"price":price,"fetched":fetched}));
                }
            }
            _ => return Err(BAD.into()),
        }
    }
    if let Some((as_of, fetched)) = fiat_time
        && as_of > 0
        && fetched > 0
        && fiat.len() >= 2
        && fiat.get("USD") == Some(&1.)
    {
        let result = json!({"provider":"switchblade","result":"success","base_code":"USD","time_last_update_unix":as_of,"fetched":fetched,"rates":fiat});
        files.insert(FIAT.into(), result.to_string());
    }
    if !crypto.is_empty() {
        files.insert(CRYPTO.into(), json!(crypto).to_string());
    }
    Ok(())
}
