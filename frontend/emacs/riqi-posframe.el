;;; riqi-posframe.el --- Candidate completion UI for Riqi -*- lexical-binding: t -*-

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

;; Completion interface for Riqi candidates using posframe.el.  This file is
;; adapted from riben-posframe.el in
;; https://github.com/akirak/emacs-dumb-japanese.

;;; Code:

(require 'cl-lib)
(require 'posframe)

(defgroup riqi-posframe nil
  "Candidate display for the Riqi Emacs frontend."
  :group 'riqi
  :group 'faces)

(defconst riqi-posframe-buffer "*riqi posframe*")

(defcustom riqi-posframe-access-keys
  (string-to-list "asdfghjkl")
  "List of shortcut keys used to select a candidate by index."
  :group 'riqi-posframe
  :type '(repeat character))

(defvar riqi-posframe--candidates nil)
(defvar riqi-posframe--selection nil)
(defvar riqi-posframe--callback nil)
(defvar riqi-posframe--load-more nil)
(defvar riqi-posframe--drill nil)

(defvar riqi-posframe-map
  (let ((map (make-sparse-keymap)))
    (define-key map (kbd "<down>") #'riqi-posframe-next)
    (define-key map (kbd "C-n") #'riqi-posframe-next)
    (define-key map (kbd "<up>") #'riqi-posframe-previous)
    (define-key map (kbd "C-p") #'riqi-posframe-previous)
    (define-key map (kbd "C-g") #'riqi-posframe-cancel)
    (define-key map (kbd "C-f") #'riqi-posframe-drill)
    (define-key map (kbd "RET") #'riqi-posframe-confirm)
    (dolist (i (number-sequence 0 (1- (length riqi-posframe-access-keys))))
      (let ((key (elt riqi-posframe-access-keys i)))
        (let ((n i))
          (let ((cmd (intern (format "riqi-posframe-confirm-%d" n))))
            (fset cmd
                  (lambda ()
                    (interactive)
                    (when (< n (length riqi-posframe--candidates))
                      (setq riqi-posframe--selection n)
                      (riqi-posframe-confirm))))
            (define-key map (vector key) cmd)))))
    map))

(defface riqi-posframe-inactive-face
  '((((class color) (min-colors 88) (background dark))
     :background "#555555" :foreground "#cccccc")
    (((class color) (min-colors 88) (background light))
     :background "gray94" :foreground "black")
    (t (:background "gray")))
  "Face for candidates.")

(defface riqi-posframe-active-face
  '((((class color) (min-colors 88) (background dark))
     :background "#99aaff" :foreground "#111111")
    (((class color) (min-colors 88) (background light))
     :background "light cyan" :foreground "black")
    (t (:background "yellow")))
  "Face for active candidates.")

(defface riqi-posframe-navigation-face
  '((((class color) (min-colors 88) (background dark))
     :background "#333333" :foreground "#dddddd")
    (((class color) (min-colors 88) (background light))
     :background "gray70" :foreground "gray35")
    (t (:background "black" :foreground "GhostWhite")))
  "Face for the key field.")

(defface riqi-posframe-description-face
  '((t :inherit shadow))
  "Face for candidate descriptions.")

(defun riqi-posframe--candidate-text (candidate)
  "Return the display text of CANDIDATE."
  (if (stringp candidate)
      candidate
    (alist-get 'text candidate)))

(defun riqi-posframe--candidate-description (candidate)
  "Return the optional description of CANDIDATE."
  (unless (stringp candidate)
    (alist-get 'description candidate)))

(defun riqi-posframe--candidate-segments (candidate)
  "Return the segments of CANDIDATE, if any."
  (unless (stringp candidate)
    (alist-get 'segments candidate)))

(cl-defun riqi-posframe-complete (candidates callback
                                           &key point load-more drill)
  "Display CANDIDATES and call CALLBACK with the selected candidate or nil.

POINT is the position near which the completion frame is shown.  When
LOAD-MORE is non-nil, it is called to append another page of candidates when
navigation moves past the last loaded candidate.  When DRILL is non-nil and
the selected candidate has multiple segments, `riqi-posframe-drill' calls it
with the candidate instead of confirming."
  (setq riqi-posframe--candidates candidates
        riqi-posframe--callback callback
        riqi-posframe--selection 0
        riqi-posframe--load-more load-more
        riqi-posframe--drill drill)
  (posframe-show
   riqi-posframe-buffer
   :string (riqi-posframe--format-candidates)
   :foreground-color (face-foreground 'riqi-posframe-inactive-face nil t)
   :background-color (face-background 'riqi-posframe-inactive-face nil t)
   :position point)
  (set-transient-map riqi-posframe-map #'riqi-posframe--keep-p
                     #'riqi-posframe-exit))

(defun riqi-posframe--keep-p ()
  (memq this-command '(riqi-posframe-next
                       riqi-posframe-previous)))

(defun riqi-posframe--format-candidates ()
  (let ((i 0))
    (with-temp-buffer
      (dolist (candidate riqi-posframe--candidates)
        (if (< i (length riqi-posframe-access-keys))
            (let ((start (point)))
              (insert (char-to-string (elt riqi-posframe-access-keys i))
                      ": ")
              (put-text-property start (point) 'face
                                 'riqi-posframe-navigation-face))
          (let ((start (point)))
            (insert "   ")
            (put-text-property start (point) 'face
                               'riqi-posframe-navigation-face)))
        (let ((start (point)))
          (insert (or (riqi-posframe--candidate-text candidate) ""))
          (when (eq i riqi-posframe--selection)
            (put-text-property start (point) 'face
                               'riqi-posframe-active-face)))
        (when-let* ((description (riqi-posframe--candidate-description candidate))
                    ((not (string-empty-p description))))
          (let ((start (point)))
            (insert " " description)
            (put-text-property start (point) 'face
                               'riqi-posframe-description-face)))
        (insert "\n")
        (cl-incf i))
      (buffer-string))))

(defun riqi-posframe-previous (&optional arg)
  (interactive "P")
  (riqi-posframe-next (if arg (- arg) -1)))

(defun riqi-posframe-next (&optional arg)
  (interactive "P")
  (let* ((arg (or arg 1))
         (max (1- (length riqi-posframe--candidates))))
    (cl-incf riqi-posframe--selection arg)
    (when (and (> riqi-posframe--selection max)
               riqi-posframe--load-more)
      (let ((more (funcall riqi-posframe--load-more)))
        (if (and (listp more) more)
            (progn
              (setq riqi-posframe--candidates
                    (append riqi-posframe--candidates more))
              (setq max (1- (length riqi-posframe--candidates))))
          (setq riqi-posframe--load-more nil))))
    (cond
     ((< riqi-posframe--selection 0)
      (setq riqi-posframe--selection 0))
     ((> riqi-posframe--selection max)
      (setq riqi-posframe--selection max)))
    (riqi-posframe--update)))

(defun riqi-posframe--update ()
  (with-current-buffer riqi-posframe-buffer
    (erase-buffer)
    (insert (riqi-posframe--format-candidates)))
  (posframe-refresh riqi-posframe-buffer))

(defun riqi-posframe-exit ()
  (interactive)
  (posframe-hide riqi-posframe-buffer))

(defun riqi-posframe-confirm ()
  (interactive)
  (funcall riqi-posframe--callback
           (and riqi-posframe--candidates
                (elt riqi-posframe--candidates riqi-posframe--selection))))

(defun riqi-posframe-drill ()
  "Enter segments mode for the selected candidate, or confirm it.

When the selected candidate has multiple segments and a drill callback was
given, hide the frame and call the callback with the candidate.  Otherwise
confirm the candidate as usual."
  (interactive)
  (let* ((candidate (and riqi-posframe--candidates
                         (elt riqi-posframe--candidates riqi-posframe--selection)))
         (segments (riqi-posframe--candidate-segments candidate)))
    (if (and segments (> (length segments) 1) riqi-posframe--drill)
        (progn
          (posframe-hide riqi-posframe-buffer)
          (funcall riqi-posframe--drill candidate))
      (riqi-posframe-confirm))))

(defun riqi-posframe-cancel ()
  (interactive)
  (posframe-hide riqi-posframe-buffer)
  (funcall riqi-posframe--callback nil))

(provide 'riqi-posframe)
;;; riqi-posframe.el ends here
