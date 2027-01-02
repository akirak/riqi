;;; riqi.el --- Emacs frontend for the Riqi kana-kanji conversion server -*- lexical-binding: t -*-

;; Copyright (C) 2022,2023,2024 by Akira Komamura

;; Author: Akira Komamura <akira.komamura@gmail.com>
;; Version: 0.1
;; Package-Requires: ((emacs "29.1") (posframe "1.1"))

;; This file is not part of GNU Emacs.

;;; License:

;; This program is free software: you can redistribute it and/or modify
;; it under the terms of the GNU General Public License as published by
;; the Free Software Foundation, either version 3 of the License, or
;; (at your option) any later version.
;;
;; This program is distributed in the hope that it will be useful,
;; but WITHOUT ANY WARRANTY; without even the implied warranty of
;; MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
;; GNU General Public License for more details.
;;
;; You should have received a copy of the GNU General Public License
;; along with this program.  If not, see <http://www.gnu.org/licenses/>.

;;; Commentary:

;; An Emacs input method frontend for the Riqi conversion server.  Type romaji
;; in a buffer and dispatch to convert the hiragana segment into kanji
;; candidates from a running `riqi serve' instance over its UNIX socket.
;;
;; This package is based on riben.el from
;; https://github.com/akirak/emacs-dumb-japanese, with the Google backend and
;; server-independent extras removed.

;;; Code:

(defgroup riqi nil
  "Emacs frontend for the Riqi kana-kanji conversion server."
  :prefix "riqi-"
  :group 'i18n)

(require 'cl-lib)
(require 'subr-x)
(require 'rx)
(require 'text-property-search)
(require 'thingatpt)
(require 'riqi-decode)
(require 'riqi-client)
(require 'riqi-posframe)
(require 'xdg)

(declare-function electric-pair-syntax-info "elec-pair")
(declare-function riqi-katakana-mode "riqi-katakana")

(defconst riqi-decode-regexp
  (rx-to-string `(+ (any "0-9a-z"
                         ,(thread-last
                            riqi-decode-punctuation-alist
                            (mapcar (lambda (cell) (char-to-string (car cell))))
                            (apply #'concat))))))

(defvar riqi-mode-map
  (let ((map (make-sparse-keymap)))
    (define-key map [remap self-insert-command] #'riqi-self-insert-command)
    map))

(defcustom riqi-mutual-exclusive-modes
  '(riqi-mode
    riqi-katakana-mode)
  "List of minor modes that should be turned off the other ones."
  :type '(repeat symbol)
  :group 'riqi)

(defcustom riqi-dispatch-trigger-alist
  '((?\, . "、")
    (?. . "。")
    (?? . "？")
    (?! . "！")
    (?\s))
  "Alist of keys that dispatch transliteration.

This is a cons cell of (CHARACTER . STRING) where CHARACTER is a
key entered in `riqi-self-insert-command' and STRING is a text
that replaces the character.

This is usually a pair of terminating punctuations.  As a special
case, the string can be nil, which only triggers transliterations
and vanishes the space."
  :type '(alist :key-type (character :tag "Character that triggers an event")
                :value-type (choice :tag "Replacement"
                                    string
                                    (const nil)))
  :group 'riqi)

(defcustom riqi-dispatch-hook nil
  "Hook run after a Riqi dispatch finishes."
  :type 'hook
  :group 'riqi)

(defcustom riqi-continue-commands
  '(delete-backward-char
    forward-char)
  "List of commands that does not terminate input."
  :type '(repeat symbol)
  :group 'riqi)

(defcustom riqi-socket-file
  (let ((socket (getenv "RIQI_SOCKET")))
    (if (and socket (not (string-empty-p socket)))
        socket
      (file-name-concat (xdg-runtime-dir) "riqi/riqi.sock")))
  "UNIX socket file used to connect to the Riqi server."
  :type 'file
  :group 'riqi)

(defcustom riqi-request-timeout 5
  "Number of seconds to wait for a Riqi server response."
  :type 'number
  :group 'riqi)

(defcustom riqi-surrounding-text-limit 100
  "Maximum number of surrounding characters sent on each side of a body.

Set to 0 to stop sending surrounding text."
  :type 'integer
  :group 'riqi)

(defcustom riqi-candidate-limit 9
  "Number of candidates requested per conversion page."
  :type 'integer
  :group 'riqi)

(defcustom riqi-document-description nil
  "Document description sent with conversion requests for this buffer.

This is a buffer-local value: nil means no description."
  :type '(choice (const :tag "None" nil) string)
  :group 'riqi)

(make-variable-buffer-local 'riqi-document-description)

(defvar-local riqi--session nil)
(defvar-local riqi--context-id nil)
(defvar riqi--counter 0)

(defun riqi-turn-off-the-other-modes (this-mode)
  "Turn off the other modes in `riqi-mutual-exclusive-modes'.

This function should be manually hooked in each mode."
  (when (memq this-mode riqi-mutual-exclusive-modes)
    (dolist (mode riqi-mutual-exclusive-modes)
      (when (and (not (eq mode this-mode))
                 (boundp mode)
                 (symbol-value mode))
        (funcall mode -1)))))

;;;###autoload
(define-minor-mode riqi-mode
  "A Japanese input method backed by the Riqi conversion server."
  :lighter "Riqi "
  (when riqi-mode
    (riqi-turn-off-the-other-modes 'riqi-mode)
    (setq deactivate-current-input-method-function
          #'riqi-mode-disable)))

;;;###autoload
(register-input-method "japanese-riqi"
                       "Japanese"
                       #'riqi-mode
                       "Riqi"
                       " Riqi")

(defun riqi-mode-disable ()
  (interactive)
  (riqi-mode -1))

(defun riqi-self-insert-command (n &optional c)
  (interactive "p")
  (unless (or (eq last-command #'riqi-self-insert-command)
              (memq last-command riqi-continue-commands))
    (cl-incf riqi--counter))
  (self-insert-command n c)
  (let ((c (char-after (1- (point)))))
    ;; Don't add properties to characters that shouldn't be transliterated.
    ;; At present, this is only spaces.
    (unless (eq c ?\s)
      (put-text-property (- (point) n)
                         (point)
                         'riqi--counter
                         riqi--counter))
    (pcase (assq c riqi-dispatch-trigger-alist)
      (`nil
       (when (thing-at-point-looking-at riqi-decode-regexp 3)
         (let ((beg (match-beginning 0))
               (end (min (match-end 0)
                         (point))))
           (catch 'riqi-self-insert
             (while (< beg end)
               (if (eq (get-char-property beg 'riqi--counter) riqi--counter)
                   (let* ((orig (buffer-substring-no-properties beg end))
                          (new (riqi-decode-romaji orig)))
                     (unless (equal new orig)
                       (delete-region beg end)
                       (goto-char beg)
                       (insert new)
                       (put-text-property beg (point) 'riqi--counter riqi--counter)
                       (put-text-property beg (1+ beg) 'riqi-original orig)
                       ;; Work around insertion by electric-pair-mode.
                       (when (bound-and-true-p electric-pair-mode)
                         (pcase (electric-pair-syntax-info c)
                           (`(,_ ,close . ,_)
                            (delete-char 1)
                            (insert (riqi-decode-romaji
                                     (char-to-string close)))
                            (backward-char)
                            (put-text-property (point) (1+ (point))
                                               'riqi--counter riqi--counter)
                            (put-text-property (point) (1+ (point))
                                               'riqi-original (char-to-string close))))))
                     (throw 'riqi-self-insert t))
                 (cl-incf beg)))))))
       (`(,_ . ,c2)
       (if (and (> (point) 2)
                (eq (get-char-property (- (point) 2) 'riqi--counter)
                    riqi--counter))
           (progn
             (delete-char (- n))
             (when c2
               (insert c2)
               (backward-char))
             (when (eq riqi--counter (get-char-property (1- (point)) 'riqi--counter))
               (riqi-dispatch (when c2 1))))
         (when c2
           (delete-char (- n))
           (when c2
             (insert c2))))))))

;;;###autoload
(defun riqi-insert-from-minibuffer ()
  "Insert Japanese from the minibuffer."
  (interactive)
  (when-let* ((input (minibuffer-with-setup-hook
                         (lambda ()
                           (riqi-mode t))
                       (read-from-minibuffer "" nil nil nil nil nil nil))))
    (insert input)))

(defun riqi-clear-properties ()
  "Clear counter properties in the current buffer."
  (interactive)
  (remove-text-properties (point-min) (point-max) '(riqi--counter)))

(defun riqi-dispatch (&optional arg)
  (interactive)
  (if (region-active-p)
      (riqi-on-region (region-beginning) (region-end))
    (when-let* ((counter (when (> (point) 1)
                           (get-char-property (1- (point)) 'riqi--counter)))
                (prop-match-beg (save-excursion
                                  (or (text-property-search-backward
                                       'riqi--counter counter t)
                                      (text-property-search-forward
                                       'riqi--counter counter t))))
                (prop-match-end (or (save-excursion
                                      (text-property-search-forward
                                       'riqi--counter counter t))
                                    prop-match-beg)))
      (riqi--dispatch (prop-match-beginning prop-match-beg)
                      (prop-match-end prop-match-end)
                      counter arg))))

(defun riqi-on-region (begin end)
  (interactive "r")
  (riqi--dispatch begin end (cl-incf riqi--counter)))

(defun riqi--original (start end)
  "Return `riqi-original' properties in region START..END."
  (apply #'concat
         (cl-loop for i from start below end
                  for original = (get-char-property i 'riqi-original)
                  when original collect original)))

(defun riqi-inc-counter ()
  "Increment the counter to confirm the last input."
  (interactive)
  (cl-incf riqi--counter))

(defun riqi--resolve-socket-file ()
  (or (and (stringp riqi-socket-file)
           (not (string-empty-p riqi-socket-file))
           riqi-socket-file)
      (let ((socket (getenv "RIQI_SOCKET")))
        (if (and socket (not (string-empty-p socket)))
            socket
          "/run/riqi/riqi.sock"))))

(defun riqi--client-error-text (err)
  (if (eq (car err) 'riqi-client-api-error)
      (format "riqi: %s: %s" (nth 1 err) (or (nth 2 err) ""))
    (format "riqi: %s" (or (nth 1 err) (error-message-string err)))))

(defun riqi--signal-user-error (err)
  (user-error "%s" (riqi--client-error-text err)))

(defun riqi--ensure-session ()
  "Return a live session for the current buffer, connecting if needed."
  (if (and riqi--session (riqi-client-live-p riqi--session))
      riqi--session
    (when riqi--session
      (riqi-client-close riqi--session)
      (setq riqi--session nil))
    (let* ((socket (riqi--resolve-socket-file))
           (parent riqi--context-id)
           (description riqi-document-description)
           (session (riqi-client-open socket)))
      (condition-case err
          (let ((context-id
                 (condition-case err2
                     (riqi-client-init session
                                       :parent-context-id parent
                                       :document-description description
                                       :timeout riqi-request-timeout)
                   (riqi-client-api-error
                    (if (and parent
                             (equal (nth 1 err2) "unknown_context"))
                        (riqi-client-init session
                                          :parent-context-id nil
                                          :document-description description
                                          :timeout riqi-request-timeout)
                      (signal (car err2) (cdr err2)))))))
            (setq riqi--session session)
            (setq riqi--context-id context-id)
            session)
        (riqi-client-error
         (riqi-client-close session)
         (signal (car err) (cdr err)))))))

(defun riqi--convert (body before after limit cursor)
  "Request candidates for BODY from the current buffer's session.

BEFORE and AFTER are surrounding text, LIMIT is the page size, and CURSOR
selects a follow-up page."
  (let ((session (riqi--ensure-session)))
    (condition-case err
        (riqi-client-convert session riqi--context-id body
                             :before before
                             :after after
                             :limit limit
                             :cursor cursor
                             :timeout riqi-request-timeout)
      (riqi-client-error
       (pcase (car err)
         ((or 'riqi-client-transport-error 'riqi-client-protocol-error)
          (riqi-client-close session)
          (when (eq riqi--session session)
            (setq riqi--session nil)))
         ('riqi-client-api-error
          (when (member (nth 1 err) '("unknown_context" "context_mismatch"))
            (riqi-client-close session)
            (when (eq riqi--session session)
              (setq riqi--session nil)))))
       (signal (car err) (cdr err))))))

(defun riqi--surrounding-text (begin end)
  "Return surrounding text around BEGIN..END, capped on each side.

The result is a cons cell (BEFORE . AFTER), with nil values when
`riqi-surrounding-text-limit' is zero."
  (let ((limit riqi-surrounding-text-limit))
    (if (and (numberp limit) (> limit 0))
        (cons (buffer-substring-no-properties
               (max (point-min) (- begin limit)) begin)
              (buffer-substring-no-properties
               end (min (point-max) (+ end limit))))
      (cons nil nil))))

(defun riqi--candidate-text (candidate)
  (if (stringp candidate)
      candidate
    (alist-get 'text candidate)))

(cl-defstruct (riqi--segment (:constructor riqi--make-segment)
                              (:copier nil))
  text source start end candidates cursor selection loaded)

(defvar-local riqi--segments nil)
(defvar-local riqi--segment-index 0)
(defvar-local riqi--segments-overlay nil)
(defvar-local riqi--segments-original nil)
(defvar-local riqi--segments-counter nil)
(defvar-local riqi--segments-original-text nil)
(defvar-local riqi--segments-forward-char nil)

(defvar riqi-segments-mode-map
  (let ((map (make-sparse-keymap)))
    (define-key map (kbd "C-f") #'riqi-segments-next)
    (define-key map (kbd "C-b") #'riqi-segments-previous)
    (define-key map (kbd "C-n") #'riqi-segments-next-candidate)
    (define-key map (kbd "C-p") #'riqi-segments-previous-candidate)
    (define-key map (kbd "RET") #'riqi-segments-accept)
    (define-key map (kbd "C-g") #'riqi-segments-cancel)
    map))

(define-minor-mode riqi-segments-mode
  "Adjust candidate segments after conversion.

Use `C-f' and `C-b' to move between segments, `C-n' and `C-p' to
reconvert the current segment, `RET' to accept, and `C-g' to
restore the original body."
  :lighter " Seg"
  :keymap riqi-segments-mode-map)

(defun riqi--segments-ensure-active ()
  (unless (and riqi-segments-mode riqi--segments)
    (user-error "No active segment selection")))

(defun riqi--segments-current ()
  (nth riqi--segment-index riqi--segments))

(defun riqi--segments-apply-properties ()
  (let ((counter riqi--segments-counter))
    (dolist (segment riqi--segments)
      (let ((start (marker-position (riqi--segment-start segment)))
            (end (marker-position (riqi--segment-end segment))))
        (when (and start end (< start end))
          (put-text-property start end 'riqi--counter counter)))))
  (when-let* ((first (car riqi--segments))
              (start (marker-position (riqi--segment-start first)))
              (end (marker-position (riqi--segment-end first)))
              ((< start end)))
    (put-text-property start (1+ start)
                       'riqi-original riqi--segments-original-text)))

(defun riqi--segments-highlight ()
  (when-let* ((overlay riqi--segments-overlay)
              (segment (riqi--segments-current))
              (start (marker-position (riqi--segment-start segment)))
              (end (marker-position (riqi--segment-end segment))))
    (move-overlay overlay start end)))

(defun riqi--segments-cleanup ()
  (when riqi--segments-overlay
    (delete-overlay riqi--segments-overlay))
  (dolist (segment riqi--segments)
    (set-marker (riqi--segment-start segment) nil)
    (set-marker (riqi--segment-end segment) nil))
  (setq riqi--segments nil
        riqi--segment-index 0
        riqi--segments-overlay nil
        riqi--segments-original nil
        riqi--segments-counter nil
        riqi--segments-original-text nil
        riqi--segments-forward-char nil)
  (when riqi-segments-mode
    (riqi-segments-mode -1)))

(defun riqi--segments-rebuild-markers (pos)
  (dolist (segment riqi--segments)
    (set-marker (riqi--segment-start segment) pos)
    (setq pos (+ pos (length (riqi--segment-text segment))))
    (set-marker (riqi--segment-end segment) pos)))

(defun riqi--segments-start (candidate begin end counter forward-char)
  (let* ((segments (alist-get 'segments candidate))
         (original (riqi--original begin end))
         (original-buffer (buffer-substring begin end))
         (result nil))
    (goto-char begin)
    (delete-region begin end)
    (dolist (item segments)
      (let* ((text (or (alist-get 'text item) ""))
             (source (or (alist-get 'source item) "")))
        (insert text)
        (push (riqi--make-segment :text text
                                  :source source
                                  :start (point-marker)
                                  :end (point-marker)
                                  :candidates nil
                                  :cursor nil
                                  :selection nil
                                  :loaded nil)
              result)))
    (setq riqi--segments (nreverse result)
          riqi--segment-index 0
          riqi--segments-original original-buffer
          riqi--segments-counter counter
          riqi--segments-original-text original
          riqi--segments-forward-char forward-char)
    (riqi--segments-rebuild-markers begin)
    (let ((first (car riqi--segments)))
      (setq riqi--segments-overlay
            (make-overlay (marker-position (riqi--segment-start first))
                          (marker-position (riqi--segment-end first)))))
    (overlay-put riqi--segments-overlay 'face 'riqi-posframe-active-face)
    (overlay-put riqi--segments-overlay 'priority 1)
    (riqi--segments-apply-properties)
    (riqi-segments-mode 1)
    (riqi--segments-highlight)))

(defun riqi-segments-next ()
  "Move to the next candidate segment."
  (interactive)
  (riqi--segments-ensure-active)
  (when (< riqi--segment-index (1- (length riqi--segments)))
    (setq riqi--segment-index (1+ riqi--segment-index))
    (riqi--segments-highlight)))

(defun riqi-segments-previous ()
  "Move to the previous candidate segment."
  (interactive)
  (riqi--segments-ensure-active)
  (when (> riqi--segment-index 0)
    (setq riqi--segment-index (1- riqi--segment-index))
    (riqi--segments-highlight)))

(defun riqi--segments-replace (segment text)
  (let* ((region-start
          (marker-position (riqi--segment-start (car riqi--segments))))
         (start (marker-position (riqi--segment-start segment)))
         (end (marker-position (riqi--segment-end segment))))
    (goto-char start)
    (delete-region start end)
    (insert text)
    (setf (riqi--segment-text segment) text)
    (riqi--segments-rebuild-markers region-start)
    (riqi--segments-apply-properties)
    (riqi--segments-highlight)))

(defun riqi--segments-cycle (delta)
  (riqi--segments-ensure-active)
  (let* ((segment (riqi--segments-current))
         (source (or (riqi--segment-source segment) "")))
    (when (string-empty-p source)
      (user-error "Segment has no source text to reconvert"))
    (let* ((start (marker-position (riqi--segment-start segment)))
           (end (marker-position (riqi--segment-end segment)))
           (surrounding (riqi--surrounding-text start end))
           (before (car surrounding))
           (after (cdr surrounding))
           (limit riqi-candidate-limit))
      (condition-case err
          (progn
            (unless (riqi--segment-loaded segment)
              (let ((response (riqi--convert source before after limit nil)))
                (setf (riqi--segment-candidates segment) (alist-get 'candidates response)
                      (riqi--segment-cursor segment) (alist-get 'next_cursor response)
                      (riqi--segment-selection segment)
                      (cl-position-if
                       (lambda (candidate)
                         (equal (riqi--candidate-text candidate)
                                (riqi--segment-text segment)))
                       (riqi--segment-candidates segment))
                      (riqi--segment-loaded segment) t)))
            (let* ((candidates (riqi--segment-candidates segment))
                   (selection (riqi--segment-selection segment)))
              (cond
               ((null candidates)
                (setf (riqi--segment-selection segment) nil))
               ((> delta 0)
                (let ((target (if selection (1+ selection) 0)))
                  (when (and (>= target (length candidates))
                             (riqi--segment-cursor segment))
                    (let ((page (riqi--convert source before after limit
                                               (riqi--segment-cursor segment))))
                      (setf (riqi--segment-cursor segment)
                            (alist-get 'next_cursor page))
                      (let ((more (alist-get 'candidates page)))
                        (if more
                            (setf (riqi--segment-candidates segment)
                                  (append candidates more))
                          (setf (riqi--segment-cursor segment) nil)))))
                  (setq candidates (riqi--segment-candidates segment))
                  (when (> (length candidates) 0)
                    (setq target (min target (1- (length candidates))))
                    (setf (riqi--segment-selection segment) target)
                    (riqi--segments-replace
                     segment (riqi--candidate-text (nth target candidates))))))
               (t
                (when selection
                  (let ((target (max 0 (1- selection))))
                    (setf (riqi--segment-selection segment) target)
                    (riqi--segments-replace
                     segment (riqi--candidate-text (nth target candidates)))))))))
        (riqi-client-error
         (riqi--signal-user-error err))))))

(defun riqi-segments-next-candidate ()
  "Reconvert the current segment to its next candidate."
  (interactive)
  (riqi--segments-cycle 1))

(defun riqi-segments-previous-candidate ()
  "Reconvert the current segment to its previous candidate."
  (interactive)
  (riqi--segments-cycle -1))

(defun riqi-segments-accept ()
  "Accept all segments and leave segments mode."
  (interactive)
  (riqi--segments-ensure-active)
  (let* ((forward-char riqi--segments-forward-char)
         (last (car (last riqi--segments)))
         (end (marker-position (riqi--segment-end last))))
    (riqi--segments-apply-properties)
    (riqi--segments-cleanup)
    (goto-char end)
    (when (numberp forward-char)
      (forward-char forward-char))
    (run-hooks 'riqi-dispatch-hook)))

(defun riqi-segments-cancel ()
  "Restore the original body and leave segments mode."
  (interactive)
  (riqi--segments-ensure-active)
  (let* ((first (car riqi--segments))
         (last (car (last riqi--segments)))
         (start (marker-position (riqi--segment-start first)))
         (end (marker-position (riqi--segment-end last)))
         (original riqi--segments-original)
         (forward-char riqi--segments-forward-char))
    (riqi--segments-cleanup)
    (goto-char start)
    (delete-region start end)
    (insert original)
    (when (numberp forward-char)
      (forward-char forward-char))))

(defun riqi--dispatch (begin end counter &optional forward-char)
  (let* ((source-buffer (current-buffer))
         (body (buffer-substring-no-properties begin end))
         (surrounding (riqi--surrounding-text begin end))
         (before (car surrounding))
         (after (cdr surrounding))
         (limit riqi-candidate-limit)
         (begin-marker (copy-marker begin))
         (end-marker (copy-marker end t))
         (response (condition-case err
                       (riqi--convert body before after limit nil)
                     (riqi-client-error
                      (set-marker begin-marker nil)
                      (set-marker end-marker nil)
                      (riqi--signal-user-error err))))
         (candidates (alist-get 'candidates response))
         (cursor (alist-get 'next_cursor response)))
    (if (null candidates)
        (progn
          (set-marker begin-marker nil)
          (set-marker end-marker nil)
          (when (numberp forward-char)
            (forward-char forward-char))
          (run-hooks 'riqi-dispatch-hook))
      (cl-labels
          ((load-more
            ()
            (when cursor
              (with-current-buffer source-buffer
                (condition-case err
                    (let ((page (riqi--convert body before after limit cursor)))
                      (setq cursor (alist-get 'next_cursor page))
                      (alist-get 'candidates page))
                  (riqi-client-error
                   (message "%s" (riqi--client-error-text err))
                   nil)))))
           (finish
            (candidate)
            (with-current-buffer source-buffer
              (let ((start (marker-position begin-marker))
                    (end (marker-position end-marker)))
                (when (and start end)
                  (when candidate
                    (let ((text (riqi--candidate-text candidate))
                          (original (riqi--original start end)))
                      (goto-char start)
                      (delete-region start end)
                      (when (stringp text)
                        (insert text)
                        (put-text-property start (point) 'riqi--counter counter)
                        (when (< start (point))
                          (put-text-property start (1+ start)
                                             'riqi-original original))))))
                (set-marker begin-marker nil)
                (set-marker end-marker nil)
                (when (numberp forward-char)
                  (forward-char forward-char))
                (run-hooks 'riqi-dispatch-hook))))
           (drill
            (candidate)
            (with-current-buffer source-buffer
              (let* ((segments (unless (stringp candidate)
                                 (alist-get 'segments candidate)))
                     (start (marker-position begin-marker))
                     (end (marker-position end-marker)))
                (if (and start end segments (> (length segments) 1))
                    (progn
                      (riqi--segments-start candidate start end counter forward-char)
                      (set-marker begin-marker nil)
                      (set-marker end-marker nil))
                  (finish candidate))))))
        (riqi-posframe-complete candidates #'finish
                                :point begin
                                :load-more #'load-more
                                :drill #'drill)))
    (when (eq this-command #'riqi-self-insert-command)
      (cl-incf riqi--counter))))

;;;###autoload
(defun riqi-set-document-description (description)
  "Set the current buffer's document description to DESCRIPTION.

DESCRIPTION is a string, or nil to clear it.  When a session is live, the
change is sent immediately with set_description."
  (interactive
   (list (if current-prefix-arg
             nil
           (let ((value (read-string "Document description (empty clears): "
                                     (or riqi-document-description ""))))
             (unless (string-empty-p value) value)))))
  (setq-local riqi-document-description description)
  (when (and riqi--session
             (riqi-client-live-p riqi--session)
             riqi--context-id)
    (condition-case err
        (riqi-client-set-description riqi--session riqi--context-id description
                                     riqi-request-timeout)
      (riqi-client-error
       (pcase (car err)
         ((or 'riqi-client-transport-error 'riqi-client-protocol-error)
          (riqi-client-close riqi--session)
          (setq riqi--session nil))
         ('riqi-client-api-error
          (when (member (nth 1 err) '("unknown_context" "context_mismatch"))
            (riqi-client-close riqi--session)
            (setq riqi--session nil)))))
       (riqi--signal-user-error err)))
  riqi-document-description)

(provide 'riqi)
;;; riqi.el ends here
