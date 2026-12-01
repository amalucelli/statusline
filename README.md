# statusline

My status line for Claude Code.

![statusline](./screenshot.png)

This is my personal status line for Claude Code, built for my own setup. I'm not accepting issues, suggestions, or pull requests, feel free to fork it and customize it for your own needs.

It shows:

- Model name — `Opus 5.5`
- Reasoning effort — `high`
- Context usage — `9%`
- Session duration — `0m`
- Context tokens / last reply's output tokens — `725k/197`
- Prompt cache hit ratio and time until it expires — `91% (54m)`, warm colours for a high hit ratio and blue when cold
- 5-hour usage limit and reset countdown — `5h:2% (4h17m)`
- 7-day usage limit and reset countdown — `7d:42% (2d10h)`

The usage limits come from Claude Code, on Pro, Max, and Ultra plans. Claude Code reports them after the first response; the last values are kept so they show at session start.

## Install

```sh
brew install --cask amalucelli/tap/statusline
```

Or from source:

```sh
cargo install --path . --root ~/.local
```

Then point Claude Code at it in `settings.json`, using the path `which statusline` prints:

```json
"statusLine": {
  "type": "command",
  "command": "/opt/homebrew/bin/statusline",
  "padding": 0
}
```

## Usage

Claude Code runs the binary with no arguments, pipes it the session JSON on stdin, and renders the single line it writes to stdout. Flags:

```sh
statusline --help     # flags and description
statusline -v         # print the version
```
