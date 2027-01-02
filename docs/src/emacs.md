# Emacs frontend

`frontend/emacs` contains `riqi.el`, an Emacs frontend based on [riben.el](https://github.com/akirak/emacs-dumb-japanese). It decodes romaji to kana while you type, connects to a running `riqi serve` instance over a UNIX socket, and presents conversion candidates in a posframe. Unlike `riben.el`, it does not include the English translation, personal noun database, `avy-riben`, or Org integration.

Requirements:

- Emacs 29.1 or later
- [posframe](https://github.com/tumashu/posframe) 1.1 or later
- A running Riqi server with a dictionary

The Emacs Lisp frontend is licensed under GPL-3.0-or-later.

## Installation and activation

Add `frontend/emacs` to `load-path`, load `riqi`, and enable `riqi-mode` (or select one of the registered input methods):

```elisp
(add-to-list 'load-path "/path/to/riqi/frontend/emacs")
(require 'riqi)

;; Enable for text buffers, or call `M-x riqi-mode' in individual buffers.
(add-hook 'text-mode-hook #'riqi-mode)

(with-eval-after-load 'riqi
  (define-key riqi-mode-map (kbd "C-j") #'riqi-dispatch)
  (define-key riqi-mode-map (kbd "C-S-j") #'riqi-inc-counter)
  (define-key riqi-mode-map (kbd "q") #'riqi-mode-disable))
```

The package registers two input methods:

- `japanese-riqi` activates `riqi-mode` for hiragana input with kana-kanji conversion.
- `japanese-riqi-katakana` activates `riqi-katakana-mode`, which decodes romaji directly to katakana and does not contact the server. Load `riqi-katakana` first (`(require 'riqi-katakana)`) so that this input method is registered when using the source checkout instead of an installed package.

You can select them with `M-x set-input-method` or bind them in your configuration. To enable `riqi-mode` directly instead, call `(riqi-mode 1)`.

## Typing and dispatching

In `riqi-mode`, typing romaji inserts decoded hiragana. The current decoded segment is tracked until you dispatch it. By default, the following trigger keys both insert punctuation and dispatch conversion for the preceding segment:

| Key | Replacement | Dispatches |
| --- | --- | --- |
| `,` | `、` | yes |
| `.` | `。` | yes |
| `?` | `？` | yes |
| `!` | `！` | yes |
| space | none (removed) | yes |

You can also call `riqi-dispatch` explicitly to convert the current segment, or use it with an active region to convert the selected text. `riqi-inc-counter` starts a new input segment without dispatching; `riqi-insert-from-minibuffer` reads Japanese input from the minibuffer using `riqi-mode` and inserts it.

`riqi-set-document-description` sets the current buffer's document description. With no prefix argument it prompts for a string (an empty string clears the description); with a prefix argument it clears it. The value is stored in the buffer-local `riqi-document-description` variable and is sent to the server when the buffer's session is initialized, or immediately with `set_description` when a session is already live.

## Selecting candidates

Candidates are shown in a posframe anchored at the converted text. The default completion keys are:

| Key | Action |
| --- | --- |
| `a` `s` `d` `f` `g` `h` `j` `k` `l` | Select candidate 1 through 9 by access key |
| `<down>`, `C-n` | Next candidate |
| `<up>`, `C-p` | Previous candidate |
| `RET` | Confirm the selected candidate |
| `C-f` | Enter segments mode for a multi-segment candidate; otherwise confirm |
| `C-g` | Cancel conversion |

The access keys come from `riqi-posframe-access-keys` (`asdfghjkl` by default) and correspond to the default `riqi-candidate-limit` of 9. Moving past the last loaded candidate requests the next page using the server's cursor. Candidate descriptions are displayed dimmed next to the candidate text.

## Segments mode

When a candidate consists of multiple segments, `C-f` enters segments mode. The candidate's text replaces the original body in the buffer, the candidate frame closes, and the current segment is highlighted. In segments mode:

| Key | Action |
| --- | --- |
| `C-f` | Move to the next segment |
| `C-b` | Move to the previous segment |
| `C-n` | Reconvert the current segment to its next candidate |
| `C-p` | Reconvert the current segment to its previous candidate |
| `RET` | Accept the segments and leave segments mode |
| `C-g` | Restore the original body and leave segments mode |

Moving between segments clamps at the first and last segment. `C-n` and `C-p` lazily convert the current segment's source text with the buffer's session, surrounding text around that segment, and `riqi-candidate-limit`, cycling through candidates and loading further pages with the server's cursor. Each segment keeps its candidate list while segments mode is active. `riqi-dispatch-hook` runs when segments mode is accepted with `RET`.

## Sessions and contexts

The frontend keeps one lazily opened session per buffer, bound to one server context per buffer:

- A session connects to `riqi-socket-file` (initialized from `RIQI_SOCKET`, or `/run/riqi/riqi.sock` when unset) and sends an `init` request.
- When a buffer has a previous context ID, a reconnecting session asks the server to fork from it. If the server no longer knows that context, the frontend retries with a fresh context.
- Closing a connection ends the session, but the context remains persisted by the server. Killing the buffer closes its session; the server-side context is not deleted.
- There is no file-to-context registry: two buffers visiting the same file have separate contexts.

Surrounding text sent with a conversion request is taken from the buffer around the converted segment, capped by `riqi-surrounding-text-limit`. Set that variable to `0` to stop sending surrounding text.

## Customization

| Variable | Default | Purpose |
| --- | --- | --- |
| `riqi-socket-file` | `RIQI_SOCKET` or `/run/riqi/riqi.sock` | Server socket path. |
| `riqi-request-timeout` | `5` | Seconds to wait for a server response. |
| `riqi-surrounding-text-limit` | `100` | Maximum surrounding characters sent on each side; `0` disables surrounding text. |
| `riqi-candidate-limit` | `9` | Number of candidates requested per page. |
| `riqi-document-description` | `nil` | Buffer-local document description sent to the server. |
| `riqi-dispatch-trigger-alist` | `, . ? ! space` | Keys that dispatch conversion and their replacement text. |
| `riqi-dispatch-hook` | `nil` | Hook run after a dispatch completes. |
| `riqi-continue-commands` | `delete-backward-char`, `forward-char` | Commands that do not end the current input segment. |
| `riqi-mutual-exclusive-modes` | `riqi-mode`, `riqi-katakana-mode` | Modes that turn each other off. |
| `riqi-posframe-access-keys` | `asdfghjkl` | Access keys for selecting candidates. |

## Connecting to a per-user server

The Home Manager module places the socket at `$XDG_RUNTIME_DIR/riqi/riqi.sock`, while the frontend defaults to `/run/riqi/riqi.sock`. Either set `RIQI_SOCKET` before Emacs starts:

```sh
export RIQI_SOCKET="$XDG_RUNTIME_DIR/riqi/riqi.sock"
```

or set the variable in Emacs after loading `riqi`:

```elisp
(setq riqi-socket-file
      (expand-file-name "riqi/riqi.sock" (getenv "XDG_RUNTIME_DIR")))
```

## Running the frontend tests

The repository's Emacs ERT tests run with:

```sh
just test-emacs
```
