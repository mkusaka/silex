# Explicit network lookups

The Weather view and the weather and rate refresh commands contact the providers below. [Translation](translate.md) has a separate opt-in command. Search and snippet expansion never initiate a weather or rate request. Root refreshes weather only with [session-specific widget consent](widgets.md#weather-refresh) for a saved city.

```sh
silex weather "San Francisco"
silex weather Austin --fahrenheit
silex rates refresh
silex rates convert 100 USD JPY
silex rates crypto
silex rates convert 0.2 ETH USD
silex rates quote AMZN
silex --demo --headless-query '$BTC' --headless-card quote-mixed --headless-render crypto.png
silex --demo --headless-query '$AMZN' --headless-render chart.png
```

## Weather

The weather command sends the supplied name to [Open-Meteo Geocoding](https://open-meteo.com/en/docs/geocoding-api). It uses the first match and sends its coordinates rounded to four decimal places to the [Open-Meteo forecast service](https://open-meteo.com/en/docs). The response identifies the location and provider, current conditions, up to ten hourly readings beginning with the current hour and up to seven days including today. Conditions use numeric WMO weather codes. No automatic IP lookup runs. City names appear in local command arguments. The CLI does not persist them.

**Save offline** in Weather writes the chosen city, units, known coordinates and forecast to private profile files `config/weather.tsv` and `share/weather-cache.tsv`. Opening Weather restores matching snapshots with their age. Changing units or clicking an hour works offline. A failed refresh of the same city retains the last reading. New results replace the files only on explicit save. Location-bearing files require `--history` during migration.

The demo uses four local city samples. Left and Right change the selected hour when the city field is empty. The Actions menu switches between five and seven days, changes units and returns to current conditions. Neither city edits nor unit changes issue network requests.

## Fiat rates

Refresh downloads the public USD rate table from [ExchangeRate-API](https://www.exchangerate-api.com/). An unavailable or invalid primary response falls back to Frankfurter. It checks the base currency, timestamp and positive finite rates. The cache contains only the filtered table and timestamps, stored atomically as `cache/fiat.json`. Conversions divide the amount by the source rate and multiply by the target rate. The result includes the provider date.

The cache is fresh for 24 hours. A failed refresh leaves the previous file intact. The explicit convert command requires a fresh snapshot. Ordinary searches retain the offline reference table for supported currencies when live data is missing. Refresh runs only on request.

## Crypto and equity prices

Use a cashtag like `$BTC` or `$AMZN` in Root. Typing and opening a result do not submit a draft. **Refresh** or an explicit CLI price request contacts the providers below. Clicking another chart range requests stock data. Tab and Shift+Tab cycle through the six ranges in either direction without sending a ticker. These keys use demo data or previously loaded prices. Choose **Refresh** for a missing range. The numeric result can be copied with Enter.

- **Crypto** fetches the USD table from Coinbase and falls back to CoinGecko. The two response formats use opposite rate directions. The cache stores USD per coin with independent timestamps for 14 tickers. Missing entries retain their original timestamps. Prices older than five minutes remain visible as stale. Currency conversions use fresh entries only. USD pairs work without a fiat snapshot.
- **Equities** submit the validated ticker and selected time range to Yahoo Finance, with a second Yahoo host as fallback. The parser checks the returned ticker, filters invalid points and keeps up to 48 samples including both endpoints. The last successful day quote is cached separately from longer ranges and marked stale after one minute. A separate button opens the corresponding page in the browser.
- **Local storage** uses `cache/crypto.json` and `cache/stock.json`. Anyone with access to the profile may be able to infer the most recently requested day ticker.
- **Demo** uses the pinned Switchblade AMZN, NVDA, AAPL and BTC-USD chart fixtures. The Bitcoin proof cards `quote-mixed`, `quote-loading` and `quote-unavailable` use synthetic content and never inspect clipboard history. Sample prices are illustrative. No live prices are asserted by tests.

## Transport and tests

The client invokes the OS curl binary directly. Configuration-file loading, URL globbing and redirects are disabled. The code permits only the named HTTPS providers with fixed paths or validated ticker segments. It sets a four-second connection timeout, a ten-second total timeout per request and a 512 KiB response cap. Errors omit provider payloads, arguments and diagnostic output.

Tests inject the geocoder and forecast payloads derived from Switchblade v0.1.3 weather tests. The USD fixture uses four values from the public endpoint dated 2026-12-29. Neither the test suite nor normal launcher startup requires network access.


## Desktop forecast

Type at least two characters to search the bundled 152-city index from Switchblade v0.1.3. Silex prioritizes exact, prefix, word and substring matches. It recognizes US state abbreviations and common Latin diacritics. **Find cities** explicitly submits the name to Open-Meteo. The 48 most recent completed lookup results remain in memory for this launcher session. Each offers at most six cities. Repeating a lookup replaces the previous entry. Select a place without contacting the forecast provider.

Select °C or °F and click **Get forecast**. For a selected or exact known city the desktop sends coordinates to the forecast service and skips geocoding. Other searches first send the city name to Open-Meteo. Neither opening the view, typing nor switching units starts a request. Requests run in a worker and the input remains disabled until the worker returns. The header shows the city and current temperature. The footer shows the live observation time and unit. Switching units converts the current, hourly and daily readings locally.

Scroll the hourly strip for later readings and the daily list for the rest of the week. The colored intervals show daily lows and highs on one scale. The white dot marks the current temperature. Hover an hour or day for precipitation probability.

Demo mode renders the upstream synthetic San Francisco readings entirely offline and starts in Fahrenheit. Its unit switch converts the displayed sample immediately. Select a forecast hour to inspect temperature, feels-like, wind and humidity. Demo startup also accepts hour indices 0 through 7 and a week view. Headless tests cover the absence of automatic network requests, success and failure responses and a disconnected worker.
