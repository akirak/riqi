;;; riqi-katakana.el --- Katakana input mode for Riqi -*- lexical-binding: t -*-

;; Copyright (C) 2022,2023,2024 by Akira Komamura

;; Author: Akira Komamura <akira.komamura@gmail.com>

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

;; A Katakana input mode using the romaji decoder.  Adapted from
;; riben-katakana.el in https://github.com/akirak/emacs-dumb-japanese.

;;; Code:

(require 'riqi)

;;;###autoload
(register-input-method "japanese-riqi-katakana"
                       "Japanese"
                       #'riqi-katakana-mode
                       "Riqi Katakana"
                       "Riqi Katakana ")

(defvar riqi-katakana-mode-map
  (let ((map (make-sparse-keymap)))
    (define-key map [remap self-insert-command]
      #'riqi-katakana-self-insert-command)
    map))

;;;###autoload
(define-minor-mode riqi-katakana-mode
  "A Katakana input mode."
  :lighter "Riqi Katakana "
  (when riqi-katakana-mode
    (riqi-turn-off-the-other-modes 'riqi-katakana-mode)
    (setq deactivate-current-input-method-function
          #'riqi-katakana-mode-disable)))

(defun riqi-katakana-mode-disable ()
  (interactive)
  (riqi-katakana-mode -1))

(defun riqi-katakana-self-insert-command (n &optional c)
  (interactive "p")
  (self-insert-command n c)
  (when (thing-at-point-looking-at riqi-decode-regexp 3)
    (let* ((beg (match-beginning 0))
           (end (match-end 0))
           (orig (buffer-substring-no-properties beg end))
           (new (riqi-decode-romaji orig)))
      (unless (equal orig new)
        (delete-region beg end)
        (goto-char beg)
        (insert (japanese-katakana new))))))

(provide 'riqi-katakana)
;;; riqi-katakana.el ends here
