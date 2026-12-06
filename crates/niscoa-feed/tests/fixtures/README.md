Synthetic frames in the Bitfinex WebSocket v2 wire format, written by hand. None of them was
recorded from the venue, and recorded frames must not be added here.

Line format, read by `tests/fixtures.rs`:

- `! subscribe <market> <symbol> <channel>`: call `subscribe`; channel is `book`, `trades`,
  `ticker` or `candles:<timeframe>`.
- `! open`: call `on_open`.
- `@ <ms>`: advance the clock.
- `< <frame>`: a text frame from the venue.
- `> <frame>`: a frame the session must have sent since the previous `>` check, in order.
- `#` starts a comment.

Checksums in `cs` frames were computed with `raw_book_checksum`; the test recomputes them.
