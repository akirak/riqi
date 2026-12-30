;;; riqi-decode-test.el --- Tests for riqi-decode.el -*- lexical-binding: t -*-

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
(require 'riqi-decode)

(ert-deftest riqi-decode-basic-romaji ()
  (dolist (case '(("aiueo" . "あいうえお")
                  ("kakikukeko" . "かきくけこ")
                  ("sashisuseso" . "さしすせそ")
                  ("tachitsuteto" . "たちつてと")
                  ("naninuneno" . "なにぬねの")
                  ("hahifuheho" . "はひふへほ")
                  ("mamimumemo" . "まみむめも")
                  ("rarirurero" . "らりるれろ")
                  ("gagigugego" . "がぎぐげご")
                  ("zazizuzezo" . "ざじずぜぞ")
                  ("dadidudedo" . "だぢづでど")
                  ("babibubebo" . "ばびぶべぼ")
                  ("papipupepo" . "ぱぴぷぺぽ")))
    (should (equal (riqi-decode-romaji (car case)) (cdr case)))))

(ert-deftest riqi-decode-digraphs-and-sokuon ()
  (dolist (case '(("sha" . "しゃ")
                  ("shu" . "しゅ")
                  ("sho" . "しょ")
                  ("cha" . "ちゃ")
                  ("chu" . "ちゅ")
                  ("cho" . "ちょ")
                  ("kya" . "きゃ")
                  ("kyu" . "きゅ")
                  ("kyo" . "きょ")
                  ("gakkou" . "がっこう")
                  ("tokkyo" . "とっきょ")
                  ("nn" . "ん")))
    (should (equal (riqi-decode-romaji (car case)) (cdr case))))
  (should (equal (riqi-decode-romaji "ka") "か"))
  (should (equal (riqi-decode-romaji "n") "n")))

(ert-deftest riqi-decode-punctuation ()
  (dolist (cell riqi-decode-punctuation-alist)
    (should (equal (riqi-decode-romaji (char-to-string (car cell)))
                   (cdr cell)))))

(ert-deftest riqi-decode-preserves-unmapped-characters ()
  (should (equal (riqi-decode-romaji "xyz") "xyz"))
  (should (equal (riqi-decode-romaji "ABC 123") "ABC 123")))

(provide 'riqi-decode-test)
;;; riqi-decode-test.el ends here
