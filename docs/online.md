# Explicit network lookups

The Weather view and the weather and rate refresh commands contact the providers below. [Translation](translate.md) has a separate opt-in command. Running a search, opening the launcher or expanding a snippet never initiates a weather or rate request.

```sh
silex weather "San Francisco"
silex weather Austin --fahrenheit
silex rates refresh
silex rates convert 100 USD JPY
```

## Weather

The weather command sends the supplied name to [Open-Meteo Geocoding](https://open-meteo.com/en/docs/geocoding-api). It uses the first match and sends its coordinates rounded to four decimal places to the [Open-Meteo forecast service](https://open-meteo.com/en/docs). The response identifies the location and provider, current conditions, up to ten hourly readings beginning with the current hour and up to seven days including today. Conditions use numeric WMO weather codes. No automatic IP lookup runs. City names appear in local command arguments. The CLI does not persist them.

**Save offline** in Weather writes the chosen city, units, known coordinates and forecast to private profile files `config/weather.tsv` and `share/weather-cache.tsv`. Opening Weather restores matching snapshots with their age. Changing units or clicking an hour works offline. A failed refresh of the same city retains the last reading. New results replace the files only on explicit save. Location-bearing files require `--history` during migration.

## Fiat rates

Refresh downloads the public USD rate table from [ExchangeRate-API](https://www.exchangerate-api.com/). It checks the base currency, timestamp and positive finite rates. The cache contains only the filtered table and timestamps, stored atomically as `cache/fiat.json`. Conversions divide the amount by the source rate and multiply by the target rate. The result includes the provider date.

The cache is fresh for 24 hours. A failed refresh leaves the previous file intact. The explicit convert command requires a fresh snapshot. Ordinary searches retain the offline reference table for supported currencies when live data is missing. Cryptocurrency feeds and background refresh are outside this implementation.

## Transport and tests

The client invokes the OS curl binary directly. Configuration-file loading, URL globbing and redirects are disabled. The code permits only the three fixed HTTPS endpoint paths. It sets a four-second connection timeout, a ten-second total timeout per request and a 512 KiB response cap. Errors omit provider payloads, arguments and diagnostic output.

Tests inject the geocoder and forecast payloads derived from Switchblade v0.1.3 weather tests. The USD fixture uses four values from the public endpoint dated 2026-12-29. Neither the test suite nor normal launcher startup requires network access.


## Desktop forecast

Type at least two characters to search the bundled 152-city index from Switchblade v0.1.3. Silex prioritizes exact, prefix, word and substring matches. It recognizes US state abbreviations and common Latin diacritics. **Find cities** explicitly submits the name to Open-Meteo. The 48 most recent completed lookup results remain in memory for this launcher session. Each offers at most six cities. Repeating a lookup replaces the previous entry. Select a place without contacting the forecast provider.

Select °C or °F and click **Get forecast**. For a selected or exact known city the desktop sends coordinates to the forecast service and skips geocoding. Other searches first send the city name to Open-Meteo. Neither opening the view, typing nor switching units starts a request. Requests run in a worker and the input remains disabled until the worker returns. The header shows the city and current temperature. The footer shows the live observation time and unit. Switching units converts the current, hourly and daily readings locally.

Scroll the hourly strip for later readings and the daily list for the rest of the week. The colored intervals show daily lows and highs on one scale. The white dot marks the current temperature. Hover an hour or day for precipitation probability.

Demo mode renders the upstream synthetic San Francisco readings entirely offline and starts in Fahrenheit. Its unit switch converts the displayed sample immediately. Select a forecast hour to inspect temperature, feels-like, wind and humidity. Demo startup also accepts hour indices 0 through 7 and a week view. Headless tests cover the absence of automatic network requests, success and failure responses and a disconnected worker.
