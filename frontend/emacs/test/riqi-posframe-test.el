;;; riqi-posframe-test.el --- Tests for riqi-posframe.el -*- lexical-binding: t -*-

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
(require 'riqi-posframe)

(defvar riqi-posframe-test--shown nil)
(defvar riqi-posframe-test--hidden nil)
(defvar riqi-posframe-test--transient nil)

(defmacro riqi-posframe-test--with-stubs (&rest body)
  (declare (indent 0))
  `(cl-letf (((symbol-function 'posframe-show)
              (lambda (_buffer &rest args)
                (setq riqi-posframe-test--shown args)
                nil))
             ((symbol-function 'posframe-refresh)
              (lambda (&rest _) nil))
             ((symbol-function 'posframe-hide)
              (lambda (&rest _)
                (setq riqi-posframe-test--hidden t)
                nil))
             ((symbol-function 'set-transient-map)
              (lambda (&rest args)
                (setq riqi-posframe-test--transient args)
                nil))
             ((symbol-function 'riqi-posframe--update)
              (lambda () nil)))
     ,@body))

(ert-deftest riqi-posframe-format-candidates-and-faces ()
  (let ((riqi-posframe-access-keys '(?a ?s))
        (riqi-posframe--candidates
         '(((text . "柿") (score . 1))
           ((text . "牡蠣") (score . 2) (description . "seafood"))
           ((text . "夏季") (score . 3))))
        (riqi-posframe--selection 1))
    (let ((formatted (riqi-posframe--format-candidates)))
      (should (equal formatted "a: 柿\ns: 牡蠣 seafood\n   夏季\n"))
      (should (eq (get-text-property 0 'face formatted)
                  'riqi-posframe-navigation-face))
      (let ((first-text (string-search "柿" formatted))
            (active-text (string-search "牡蠣" formatted))
            (description (string-search "seafood" formatted)))
        (should (null (get-text-property first-text 'face formatted)))
        (should (eq (get-text-property active-text 'face formatted)
                    'riqi-posframe-active-face))
        (should (eq (get-text-property description 'face formatted)
                    'riqi-posframe-description-face))))))

(ert-deftest riqi-posframe-complete-and-confirm ()
  (riqi-posframe-test--with-stubs
   (let ((chosen :none)
         (candidates '(((text . "one")) ((text . "two")))))
     (riqi-posframe-complete candidates
                             (lambda (candidate) (setq chosen candidate))
                             :point 5)
     (should (equal (plist-get riqi-posframe-test--shown :string)
                    "a: one\ns: two\n"))
     (should (= (plist-get riqi-posframe-test--shown :position) 5))
     (should (eq riqi-posframe--selection 0))
     (let ((command (lookup-key riqi-posframe-map (vector ?s))))
       (should (commandp command))
       (funcall command))
     (should (equal chosen '((text . "two"))))
     (should (eq riqi-posframe--selection 1))
     (setq riqi-posframe-test--hidden nil)
     (riqi-posframe-complete candidates
                             (lambda (candidate) (setq chosen candidate)))
     (riqi-posframe-cancel)
     (should (null chosen))
     (should riqi-posframe-test--hidden))))

(ert-deftest riqi-posframe-navigation-loads-pages-lazily ()
  (riqi-posframe-test--with-stubs
   (let ((load-calls 0)
         (chosen :none)
         (riqi-posframe--candidates '(((text . "一"))
                                      ((text . "二")))))
     (riqi-posframe-complete riqi-posframe--candidates
                             (lambda (candidate) (setq chosen candidate))
                             :load-more
                             (lambda ()
                               (cl-incf load-calls)
                               (if (= load-calls 1)
                                   '(((text . "三")))
                                 nil)))
     (should (= riqi-posframe--selection 0))
     (riqi-posframe-previous)
     (should (= riqi-posframe--selection 0))
     (should (= load-calls 0))
     (riqi-posframe-next)
     (should (= riqi-posframe--selection 1))
     (should (= load-calls 0))
     (riqi-posframe-next)
     (should (= riqi-posframe--selection 2))
     (should (= load-calls 1))
     (should (= (length riqi-posframe--candidates) 3))
     (riqi-posframe-next)
     (should (= riqi-posframe--selection 2))
     (should (= load-calls 2))
     (riqi-posframe-next)
     (should (= riqi-posframe--selection 2))
     (should (= load-calls 2))
     (riqi-posframe-confirm)
     (should (equal chosen '((text . "三")))))))

(ert-deftest riqi-posframe-drill-enters-segments-or-confirms ()
  (riqi-posframe-test--with-stubs
   (let* ((drilled :none)
          (chosen :none)
          (multi '((text . "柿ABC")
                  (score . 1)
                  (segments . (((text . "柿") (source . "かき"))
                               ((text . "ABC") (source . "ABC"))))))
          (single '((text . "柿") (score . 1)))
          (drill (lambda (candidate) (setq drilled candidate))))
     (should (eq (lookup-key riqi-posframe-map (kbd "C-f"))
                 #'riqi-posframe-drill))
     (riqi-posframe-complete (list multi)
                             (lambda (candidate) (setq chosen candidate))
                             :drill drill)
     (riqi-posframe-drill)
     (should (equal drilled multi))
     (should (eq chosen :none))
     (should riqi-posframe-test--hidden)
     (setq riqi-posframe-test--hidden nil
           chosen :none)
     (riqi-posframe-complete (list single)
                             (lambda (candidate) (setq chosen candidate))
                             :drill drill)
     (riqi-posframe-drill)
     (should (equal chosen single))
     (should-not riqi-posframe-test--hidden)
     (setq chosen :none)
     (riqi-posframe-complete (list multi)
                             (lambda (candidate) (setq chosen candidate)))
     (riqi-posframe-drill)
     (should (equal chosen multi))
     (should (eq drilled multi)))))

(provide 'riqi-posframe-test)
;;; riqi-posframe-test.el ends here
