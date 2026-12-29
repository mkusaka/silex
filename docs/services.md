# Optional services

## Ask AI and model selection

Open **Set Default AI Command Model** and enter an OpenAI-compatible base URL and model ID. The default base is the local Ollama-compatible address `http://127.0.0.1:11434/v1`. **Fetch models** requests `GET /models` from that server only when pressed. A model can also be entered without making a request. Saving writes the endpoint and model ID to `config/ai.json` and opens **Ask AI**.

**Send** submits the message and up to eight recent exchanges from the current view to `POST /chat/completions`. The request contains no tools, clipboard data, file attachments or authorization headers. Conversation data lives in memory and is cleared when leaving chat, switching models or opening a new chat. Limits are 16 KiB per prompt, 64 KiB of message text per request, and 64 KiB per text reply. Server-side history, logging and billing depend on the selected provider. Use a trusted local service or HTTPS gateway. Avoid sensitive information. Authentication and native OpenCode sessions, model variants, streaming, permissions, and session resumption are not implemented.

Remote endpoints require HTTPS. Query strings, fragments and embedded credentials are rejected. Local HTTP is limited to localhost and loopback addresses and bypasses configured proxies. Curl configuration and redirects are disabled. The client accepts only status 200 with up to 1 MiB of JSON and suppresses provider diagnostics. **Cancel** terminates an ongoing local transfer and discards pending results. It cannot recall data already received by a server.

## Dictionary & Thesaurus

Enter a word, or a phrase with `def`, `syn` or `etym` to select a tab. Local lookup reads a Switchblade DICT_V1 file from `share/dict` under the profile, for example `sea_ice.tsv` for “sea ice”. The parser handles headwords, pronunciations, definitions, examples, synonyms, antonyms, origins and roots. Files can be supplied manually. There is no background refresh.

**Look up online** sends the word to Dictionary API, Datamuse and English Wiktionary using curl. Datamuse results include related words, which need not be synonyms. Partial results can still be displayed if a provider fails. The ten most recent entries remain available within the view. Select a related word to prepare another lookup. Editing the query and switching tabs do not issue requests.

## GIF

Place local GIFs in `config/gifs` or add a tab-separated `library` entry in `config/gif.tsv` with an absolute path or a path starting with `~/`. Silex lists both the top level and its `gifs` subdirectory. An optional `gifs.tsv` at the top level supplies file names, tags and source links. The header is `file`, `tags`, `source` separated by tabs. Search requires all words, preferring a name prefix, then a name substring, then tags or filenames. Copy a selected path or its HTTPS source link without opening it.

**Preview** sends an explicitly selected local file through FFmpeg on standard input. Only the GIF demuxer and pipe protocol are used. Limits are 16 MiB, 4,096 pixels per dimension and a ten-second decode deadline. The preview repeats up to 64 frames at 256 × 144 and 8 fps. Source files are unchanged. Remote downloads, conversion, captions, index editing and direct image paste are not implemented.

## Tests

Run the `services` test filter with the default desktop features. Synthetic data exercises model parsing, validation and persistence, request boundaries, dictionary formats and providers, GIF indexing and ordering, demo isolation and cancellation. Tests do not require access to any live provider, browser, clipboard or personal GIFs.
