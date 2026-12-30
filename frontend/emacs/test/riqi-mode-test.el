;;; riqi-mode-test.el --- Tests for riqi.el mode behavior -*- lexical-binding: t -*-

;; Copyright (C) 2022,2023,2024 by Akira Komamura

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

;;; Code:

(require 'ert)
(require 'cl-lib)
(require 'riqi)
(require 'riqi-katakana)

(defvar riqi-mode-test--shown nil)

(defmacro riqi-mode-test--with-ui-stubs (&rest body)
  (declare (indent 0))
  `(cl-letf (((symbol-function 'posframe-show)
              (lambda (&rest args)
                (setq riqi-mode-test--shown args)
                nil))
             ((symbol-function 'posframe-refresh)
              (lambda (&rest _) nil))
             ((symbol-function 'posframe-hide)
              (lambda (&rest _) nil))
             ((symbol-function 'set-transient-map)
              (lambda (&rest _) nil))
             ((symbol-function 'riqi-posframe--update)
              (lambda () nil)))
     ,@body))

(defun riqi-mode-test--type (string)
  "Type STRING through `riqi-self-insert-command'."
  (let ((last-command nil)
        (this-command 'riqi-self-insert-command))
    (dolist (char (string-to-list string))
      (riqi-self-insert-command 1 char)
      (setq last-command 'riqi-self-insert-command))))

(defun riqi-mode-test--convert-response (&optional next-cursor)
  (list (cons 'candidates
              (list '((text . "柿") (score . 1))
                    '((text . "牡蠣") (score . 2) (description . "seafood"))))
        (cons 'next_cursor next-cursor)))

(ert-deftest riqi-mode-decodes-romaji-on-insert ()
  (with-temp-buffer
    (let ((riqi--counter 0))
      (riqi-mode-test--type "kaki")
      (should (equal (buffer-string) "かき"))
      (should (= (get-char-property 1 'riqi--counter)
                 (get-char-property 2 'riqi--counter)))
      (should (equal (get-char-property 1 'riqi-original) "ka"))
      (should (equal (get-char-property 2 'riqi-original) "ki")))))

(ert-deftest riqi-mode-trigger-punctuation-without-input-does-not-dispatch ()
  (with-temp-buffer
    (let ((riqi--counter 0)
          (called nil))
      (cl-letf (((symbol-function 'riqi--convert)
                 (lambda (&rest _) (setq called t))))
        (riqi-mode-test--type ",")
        (should (equal (buffer-string) "、"))
        (should-not called)))))

(ert-deftest riqi-mode-dispatch-and-confirm-replaces-body ()
  (with-temp-buffer
    (let* ((riqi--counter 0)
           (requests nil)
           (hooked nil)
           (riqi-dispatch-hook (list (lambda () (setq hooked t)))))
      (cl-letf (((symbol-function 'riqi--convert)
                 (lambda (body before after limit cursor)
                   (push (list body before after limit cursor) requests)
                   (riqi-mode-test--convert-response)))
                ((symbol-function 'posframe-show)
                 (lambda (_buffer &rest args)
                   (setq riqi-mode-test--shown args) nil))
                ((symbol-function 'posframe-refresh) (lambda (&rest _) nil))
                ((symbol-function 'posframe-hide) (lambda (&rest _) nil))
                ((symbol-function 'set-transient-map) (lambda (&rest _) nil))
                ((symbol-function 'riqi-posframe--update) (lambda () nil)))
        (riqi-mode-test--type "kaki,")
        (should (equal requests '(("かき" "" "、" 9 nil))))
        (should (equal (buffer-string) "かき、"))
        (should (plist-get riqi-mode-test--shown :string))
        (should (string-match-p "柿" (plist-get riqi-mode-test--shown :string)))
        (should (= (plist-get riqi-mode-test--shown :position) 1))
        (riqi-posframe-confirm)
        (should (equal (buffer-string) "柿、"))
        (should (= (point) 3))
        (should (= (get-char-property 1 'riqi--counter) 1))
        (should (equal (get-char-property 1 'riqi-original) "kaki"))
        (should hooked)))))

(ert-deftest riqi-mode-space-trigger-uses-access-key-selection ()
  (with-temp-buffer
    (let ((riqi--counter 0)
          (requests nil))
      (cl-letf (((symbol-function 'riqi--convert)
                 (lambda (&rest args)
                   (push args requests)
                   (riqi-mode-test--convert-response)))
                ((symbol-function 'posframe-show) (lambda (&rest _) nil))
                ((symbol-function 'posframe-refresh) (lambda (&rest _) nil))
                ((symbol-function 'posframe-hide) (lambda (&rest _) nil))
                ((symbol-function 'set-transient-map) (lambda (&rest _) nil))
                ((symbol-function 'riqi-posframe--update) (lambda () nil)))
        (riqi-mode-test--type "kaki ")
        (should (equal (buffer-string) "かき"))
        (funcall (lookup-key riqi-posframe-map (vector ?s)))
        (should (equal (buffer-string) "牡蠣"))
        (should (= (point) 3))))))

(ert-deftest riqi-mode-cancel-leaves-body-and-keeps-punctuation ()
  (with-temp-buffer
    (let* ((riqi--counter 0)
           (hooked nil)
           (riqi-dispatch-hook (list (lambda () (setq hooked t)))))
      (cl-letf (((symbol-function 'riqi--convert)
                 (lambda (&rest _) (riqi-mode-test--convert-response)))
                ((symbol-function 'posframe-show) (lambda (&rest _) nil))
                ((symbol-function 'posframe-refresh) (lambda (&rest _) nil))
                ((symbol-function 'posframe-hide) (lambda (&rest _) nil))
                ((symbol-function 'set-transient-map) (lambda (&rest _) nil))
                ((symbol-function 'riqi-posframe--update) (lambda () nil)))
        (riqi-mode-test--type "kaki,")
        (riqi-posframe-cancel)
        (should (equal (buffer-string) "かき、"))
        (should (= (point) 4))
        (should hooked)))))

(ert-deftest riqi-mode-conversion-error-leaves-buffer-unchanged ()
  (with-temp-buffer
    (let ((riqi--counter 0)
          (shown nil))
      (cl-letf (((symbol-function 'riqi--convert)
                 (lambda (&rest _)
                   (signal 'riqi-client-api-error
                           '("invalid_request" "bad body"))))
                ((symbol-function 'posframe-show)
                 (lambda (&rest _) (setq shown t) nil)))
        (let ((err (should-error (riqi-mode-test--type "kaki ")
                                 :type 'user-error)))
          (should (string-match-p "riqi: invalid_request: bad body"
                                  (error-message-string err))))
        (should (equal (buffer-string) "かき"))
        (should-not shown)))))

(ert-deftest riqi-mode-region-dispatch-replaces-region ()
  (with-temp-buffer
    (let ((riqi--counter 0)
          (requests nil))
      (insert "あかいかき")
      (cl-letf (((symbol-function 'riqi--convert)
                 (lambda (body before after limit cursor)
                   (push (list body before after limit cursor) requests)
                   (riqi-mode-test--convert-response)))
                ((symbol-function 'posframe-show) (lambda (&rest _) nil))
                ((symbol-function 'posframe-refresh) (lambda (&rest _) nil))
                ((symbol-function 'posframe-hide) (lambda (&rest _) nil))
                ((symbol-function 'set-transient-map) (lambda (&rest _) nil))
                ((symbol-function 'riqi-posframe--update) (lambda () nil)))
        (riqi-on-region 4 6)
        (should (equal (nth 0 requests)
                       '("かき" "あかい" "" 9 nil)))
        (riqi-posframe-confirm)
        (should (equal (buffer-string) "あかい柿"))
        (should (equal (get-char-property 4 'riqi-original) ""))))))

(ert-deftest riqi-mode-surrounding-text-is-capped-and-can-be-disabled ()
  (with-temp-buffer
    (insert "あいうかきえお")
    (let ((requests nil)
          (riqi--counter 0)
          (riqi-surrounding-text-limit 2))
      (cl-letf (((symbol-function 'riqi--convert)
                 (lambda (body before after limit cursor)
                   (push (list body before after limit cursor) requests)
                   (riqi-mode-test--convert-response)))
                ((symbol-function 'posframe-show) (lambda (&rest _) nil))
                ((symbol-function 'posframe-refresh) (lambda (&rest _) nil))
                ((symbol-function 'posframe-hide) (lambda (&rest _) nil))
                ((symbol-function 'set-transient-map) (lambda (&rest _) nil))
                ((symbol-function 'riqi-posframe--update) (lambda () nil)))
        (riqi--dispatch 4 6 (cl-incf riqi--counter))
        (should (equal (nth 0 requests)
                       '("かき" "いう" "えお" 9 nil)))
        (riqi-posframe-cancel)))
    (erase-buffer)
    (insert "あいうかきえお")
    (let ((requests nil)
          (riqi--counter 0)
          (riqi-surrounding-text-limit 0))
      (cl-letf (((symbol-function 'riqi--convert)
                 (lambda (body before after limit cursor)
                   (push (list body before after limit cursor) requests)
                   (riqi-mode-test--convert-response)))
                ((symbol-function 'posframe-show) (lambda (&rest _) nil))
                ((symbol-function 'posframe-refresh) (lambda (&rest _) nil))
                ((symbol-function 'posframe-hide) (lambda (&rest _) nil))
                ((symbol-function 'set-transient-map) (lambda (&rest _) nil))
                ((symbol-function 'riqi-posframe--update) (lambda () nil)))
        (riqi--dispatch 4 6 (cl-incf riqi--counter))
        (should (equal (nth 0 requests)
                       '("かき" nil nil 9 nil)))
        (riqi-posframe-cancel)))))

(ert-deftest riqi-mode-pagination-loads-next-page-when-navigating ()
  (with-temp-buffer
    (let ((riqi--counter 0)
          (requests nil)
          (riqi-candidate-limit 2))
      (cl-letf (((symbol-function 'riqi--convert)
                 (lambda (body before after limit cursor)
                   (push (list body before after limit cursor) requests)
                   (if cursor
                       (list (cons 'candidates
                                   (list '((text . "夏季") (score . 3))))
                             (cons 'next_cursor nil))
                     (list (cons 'candidates
                                 (list '((text . "柿") (score . 1))
                                       '((text . "牡蠣") (score . 2))))
                           (cons 'next_cursor "cursor-1")))))
                ((symbol-function 'posframe-show) (lambda (&rest _) nil))
                ((symbol-function 'posframe-refresh) (lambda (&rest _) nil))
                ((symbol-function 'posframe-hide) (lambda (&rest _) nil))
                ((symbol-function 'set-transient-map) (lambda (&rest _) nil))
                ((symbol-function 'riqi-posframe--update) (lambda () nil)))
        (riqi-mode-test--type "kaki ")
        (riqi-posframe-next)
        (riqi-posframe-next)
        (let ((ordered (nreverse requests)))
          (should (equal (mapcar (lambda (r) (nth 4 r)) ordered)
                         '(nil "cursor-1")))
          (should (equal (mapcar (lambda (r) (nth 3 r)) ordered) '(2 2))))
        (riqi-posframe-confirm)
        (should (equal (buffer-string) "夏季"))))))

(ert-deftest riqi-mode-document-description-is-buffer-local ()
  (with-temp-buffer
    (let ((called nil))
      (cl-letf (((symbol-function 'riqi-client-set-description)
                 (lambda (&rest _) (setq called t))))
        (should (null riqi-document-description))
        (should (equal (riqi-set-document-description "メモ") "メモ"))
        (should (equal riqi-document-description "メモ"))
        (should-not called)
        (should (null (riqi-set-document-description nil)))
        (should (null riqi-document-description))
        (should-not called)))))

(ert-deftest riqi-katakana-mode-decodes-to-katakana ()
  (with-temp-buffer
    (let ((last-command nil)
          (this-command 'riqi-katakana-self-insert-command))
      (dolist (char (string-to-list "kaki"))
        (riqi-katakana-self-insert-command 1 char)
        (setq last-command 'riqi-katakana-self-insert-command)))
    (should (equal (buffer-string) "カキ"))))

(provide 'riqi-mode-test)
;;; riqi-mode-test.el ends here
