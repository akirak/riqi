;;; riqi-client-test.el --- Tests for riqi-client.el and session lifecycle -*- lexical-binding: t -*-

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
(require 'riqi-client)
(require 'riqi)
(require 'riqi-test-helper)

(defmacro riqi-client-test--with-session (session socket &rest body)
  (declare (indent 2))
  `(let ((,session nil))
     (unwind-protect
         (progn
           (setq ,session (riqi-client-open ,socket))
           ,@body)
       (when ,session
         (riqi-client-close ,session)))))

(defun riqi-client-test--handler (_server request)
  (pcase (alist-get 'type request)
    ("init"
     (list (cons 'context_id "ctx-1")))
    ("convert"
     (if (equal (alist-get 'cursor request) "cursor-1")
         (list (cons 'candidates
                     (vector (list (cons 'text "夏季")
                                   (cons 'score 2))))
               (cons 'next_cursor :null))
       (list (cons 'candidates
                   (vector (list (cons 'text "柿")
                                 (cons 'score 1))
                           (list (cons 'text "牡蠣")
                                 (cons 'score 2)
                                 (cons 'description "seafood"))))
             (cons 'next_cursor "cursor-1"))))
    (_
     (list (cons 'error
                 (list (cons 'code "invalid_request")
                       (cons 'message "unexpected request")))))))

(ert-deftest riqi-client-init-and-convert-roundtrip ()
  (riqi-test-with-server server #'riqi-client-test--handler
    (riqi-client-test--with-session session
        (riqi-test-server-socket server)
      (should (equal (riqi-client-init session :timeout 2) "ctx-1"))
      (let ((request (riqi-test-server-last-request server)))
        (should (equal (alist-get 'type request) "init"))
        (should (equal (alist-get 'protocol_version request) 1))
        (should-not (assq 'parent_context_id request))
        (should-not (assq 'document_description request)))
      (let ((response (riqi-client-convert session "ctx-1" "かき"
                                           :before "前文"
                                           :after "後文"
                                           :limit 9
                                           :timeout 2)))
        (let ((candidates (alist-get 'candidates response)))
          (should (equal (mapcar (lambda (c) (alist-get 'text c)) candidates)
                         '("柿" "牡蠣")))
          (should (equal (alist-get 'description (nth 1 candidates)) "seafood")))
        (should (equal (alist-get 'next_cursor response) "cursor-1")))
      (let ((request (riqi-test-server-last-request server))
            (surrounding nil))
        (should (equal (alist-get 'type request) "convert"))
        (should (equal (alist-get 'context_id request) "ctx-1"))
        (should (equal (alist-get 'body request) "かき"))
        (should (equal (alist-get 'limit request) 9))
        (should-not (assq 'cursor request))
        (setq surrounding (alist-get 'surrounding_text request))
        (should (equal (alist-get 'before surrounding) "前文"))
        (should (equal (alist-get 'after surrounding) "後文")))
      (let ((response (riqi-client-convert session "ctx-1" "かき"
                                           :limit 9
                                           :cursor "cursor-1"
                                           :timeout 2)))
        (should (equal (mapcar (lambda (c) (alist-get 'text c))
                               (alist-get 'candidates response))
                       '("夏季")))
        (should (null (alist-get 'next_cursor response))))
      (let ((request (riqi-test-server-last-request server)))
        (should (equal (alist-get 'cursor request) "cursor-1"))
        (should (equal (alist-get 'body request) "かき"))))))

(ert-deftest riqi-client-init-fork-and-set-description-null ()
  (riqi-test-with-server
      server
      (lambda (_server request)
        (pcase (alist-get 'type request)
          ("init" '((context_id . "ctx-child")))
          ("set_description" '((ok . t)))
          (_ '((error . ((code . "invalid_request")
                         (message . "unexpected")))))))
    (riqi-client-test--with-session session
        (riqi-test-server-socket server)
      (should (equal (riqi-client-init session
                                       :parent-context-id "ctx-parent"
                                       :document-description "メモ"
                                       :default-source-language "ja-Hira"
                                       :default-target-language "ja"
                                       :timeout 2)
                     "ctx-child"))
      (let ((request (riqi-test-server-last-request server)))
        (should (equal (alist-get 'parent_context_id request) "ctx-parent"))
        (should (equal (alist-get 'document_description request) "メモ"))
        (should (equal (alist-get 'default_source_language request) "ja-Hira"))
        (should (equal (alist-get 'default_target_language request) "ja")))
      (riqi-client-set-description session "ctx-child" nil 2)
      (let ((request (riqi-test-server-last-request server)))
        (should (equal (alist-get 'type request) "set_description"))
        (should (equal (alist-get 'context_id request) "ctx-child"))
        (should (eq (alist-get 'description request) :null)))
      (riqi-client-set-description session "ctx-child" "説明" 2)
      (let ((request (riqi-test-server-last-request server)))
        (should (equal (alist-get 'description request) "説明"))))))

(ert-deftest riqi-client-api-errors ()
  (riqi-test-with-server
      server
      (lambda (_server request)
        (pcase (alist-get 'type request)
          ("init" '((context_id . "ctx-1")))
          ("convert" '((error . ((code . "invalid_cursor")
                                (message . "cursor is malformed")))))
          (_ '((error . ((code . "invalid_request")
                         (message . "unexpected")))))))
    (riqi-client-test--with-session session
        (riqi-test-server-socket server)
      (should (equal (riqi-client-init session :timeout 2) "ctx-1"))
      (let (caught)
        (condition-case err
            (riqi-client-convert session "ctx-1" "かき"
                                 :cursor "bad" :timeout 2)
          (riqi-client-api-error (setq caught err)))
        (should caught)
        (should (equal (nth 1 caught) "invalid_cursor"))
        (should (equal (nth 2 caught) "cursor is malformed"))))))

(ert-deftest riqi-client-rejects-missing-context-id ()
  (riqi-test-with-server
      server
      (lambda (_server request)
        (pcase (alist-get 'type request)
          ("init" '((ok . t)))
          (_ '((ok . t)))))
    (riqi-client-test--with-session session
        (riqi-test-server-socket server)
      (should-error (riqi-client-init session :timeout 2)
                    :type 'riqi-client-protocol-error))))

(ert-deftest riqi-client-rejects-invalid-json ()
  (riqi-test-with-server
      server
      (lambda (_server request)
        (pcase (alist-get 'type request)
          ("init" '((context_id . "ctx-1")))
          ("convert" '(:raw . "not json\n"))
          (_ '((error . ((code . "invalid_request")
                         (message . "unexpected")))))))
    (riqi-client-test--with-session session
        (riqi-test-server-socket server)
      (should (equal (riqi-client-init session :timeout 2) "ctx-1"))
      (should-error (riqi-client-convert session "ctx-1" "かき" :timeout 2)
                    :type 'riqi-client-protocol-error)
      (should-not (riqi-client-live-p session)))))

(ert-deftest riqi-client-transport-close-and-timeout ()
  (riqi-test-with-server
      server
      (lambda (_server request)
        (pcase (alist-get 'type request)
          ("init" '((context_id . "ctx-1")))
          ("convert"
           (if (equal (alist-get 'body request) "close")
               :close
             :ignore))
          (_ '((error . ((code . "invalid_request")
                         (message . "unexpected")))))))
    (riqi-client-test--with-session session
        (riqi-test-server-socket server)
      (should (equal (riqi-client-init session :timeout 2) "ctx-1"))
      (should-error (riqi-client-convert session "ctx-1" "close" :timeout 2)
                    :type 'riqi-client-transport-error)
      (should-not (riqi-client-live-p session))))
  (riqi-test-with-server
      server
      (lambda (_server request)
        (pcase (alist-get 'type request)
          ("init" '((context_id . "ctx-1")))
          ("convert" :ignore)
          (_ '((error . ((code . "invalid_request")
                         (message . "unexpected")))))))
    (riqi-client-test--with-session session
        (riqi-test-server-socket server)
      (should (equal (riqi-client-init session :timeout 2) "ctx-1"))
      (should-error (riqi-client-convert session "ctx-1" "かき" :timeout 0.1)
                    :type 'riqi-client-transport-error)
      (should-not (riqi-client-live-p session)))))

(ert-deftest riqi-buffer-session-forks-on-reconnect ()
  (let ((handler
         (lambda (_server request)
           (pcase (alist-get 'type request)
             ("init"
              (let ((parent (alist-get 'parent_context_id request)))
                (cond
                 ((null parent) '((context_id . "ctx-1")))
                 ((equal parent "ctx-1") '((context_id . "ctx-2")))
                 (t '((error . ((code . "unknown_context")
                                (message . "unknown context"))))))))
             ("convert"
              (pcase (alist-get 'context_id request)
                ("ctx-1" :close)
                ("ctx-2" '((candidates . [((text . "牡蠣"))])
                            (next_cursor . :null)))
                (_ '((error . ((code . "unknown_context")
                               (message . "unknown context")))))))
             (_ '((error . ((code . "invalid_request")
                            (message . "unexpected")))))))))
    (riqi-test-with-server server handler
      (with-temp-buffer
        (let ((riqi-socket-file (riqi-test-server-socket server))
              (riqi-request-timeout 2))
          (setq-local riqi-document-description "メモ")
          (unwind-protect
              (progn
                (should-error (riqi--convert "かき" nil nil 9 nil)
                              :type 'riqi-client-transport-error)
                (should (equal riqi--context-id "ctx-1"))
                (should-not riqi--session)
                (let ((response (riqi--convert "かき" nil nil 9 nil)))
                  (should (equal (mapcar (lambda (c) (alist-get 'text c))
                                         (alist-get 'candidates response))
                                 '("牡蠣"))))
                (should (equal riqi--context-id "ctx-2"))
                (should (riqi-client-live-p riqi--session))
                (let ((requests (riqi-test-server-requests server)))
                  (should (equal (mapcar (lambda (r) (alist-get 'type r)) requests)
                                 '("init" "convert" "init" "convert")))
                  (should-not (assq 'parent_context_id (nth 0 requests)))
                  (should (equal (alist-get 'document_description (nth 0 requests))
                                 "メモ"))
                  (should (equal (alist-get 'context_id (nth 1 requests))
                                 "ctx-1"))
                  (should (equal (alist-get 'parent_context_id (nth 2 requests))
                                 "ctx-1"))
                  (should (equal (alist-get 'document_description (nth 2 requests))
                                 "メモ"))
                  (should (equal (alist-get 'context_id (nth 3 requests))
                                 "ctx-2"))))
            (when riqi--session
              (riqi-client-close riqi--session)
              (setq riqi--session nil))))))))

(ert-deftest riqi-buffer-session-retries-fresh-context-on-unknown-parent ()
  (let ((handler
         (lambda (_server request)
           (pcase (alist-get 'type request)
             ("init"
              (let ((parent (alist-get 'parent_context_id request)))
                (cond
                 ((null parent) '((context_id . "ctx-new")))
                 (t '((error . ((code . "unknown_context")
                                (message . "unknown context"))))))))
             ("convert" '((candidates . [((text . "柿"))])
                          (next_cursor . :null)))
             (_ '((error . ((code . "invalid_request")
                            (message . "unexpected")))))))))
    (riqi-test-with-server server handler
      (with-temp-buffer
        (let ((riqi-socket-file (riqi-test-server-socket server))
              (riqi-request-timeout 2))
          (setq-local riqi--context-id "ctx-stale")
          (unwind-protect
              (progn
                (riqi--convert "かき" nil nil 9 nil)
                (should (equal riqi--context-id "ctx-new"))
                (let ((requests (riqi-test-server-requests server)))
                  (should (equal (mapcar (lambda (r) (alist-get 'type r)) requests)
                                 '("init" "init" "convert")))
                  (should (equal (alist-get 'parent_context_id (nth 0 requests))
                                 "ctx-stale"))
                  (should-not (assq 'parent_context_id (nth 1 requests)))
                  (should (equal (alist-get 'context_id (nth 2 requests))
                                 "ctx-new"))))
            (when riqi--session
              (riqi-client-close riqi--session)
              (setq riqi--session nil))))))))

(ert-deftest riqi-set-document-description-updates-live-session ()
  (riqi-test-with-server
      server
      (lambda (_server request)
        (pcase (alist-get 'type request)
          ("init" '((context_id . "ctx-1")))
          ("set_description" '((ok . t)))
          (_ '((error . ((code . "invalid_request")
                         (message . "unexpected")))))))
    (with-temp-buffer
      (let ((riqi-socket-file (riqi-test-server-socket server))
            (riqi-request-timeout 2))
        (unwind-protect
            (progn
              (riqi--ensure-session)
              (should (riqi-client-live-p riqi--session))
              (should (equal (riqi-set-document-description "メモ") "メモ"))
              (should (equal riqi-document-description "メモ"))
              (let ((request (riqi-test-server-last-request server)))
                (should (equal (alist-get 'type request) "set_description"))
                (should (equal (alist-get 'context_id request) "ctx-1"))
                (should (equal (alist-get 'description request) "メモ")))
              (should (null (riqi-set-document-description nil)))
              (should (null riqi-document-description))
              (let ((request (riqi-test-server-last-request server)))
                (should (equal (alist-get 'type request) "set_description"))
                (should (eq (alist-get 'description request) :null))))
          (when riqi--session
            (riqi-client-close riqi--session)
            (setq riqi--session nil)))))))

(ert-deftest riqi-client-validates-candidate-segments ()
  (riqi-test-with-server
      server
      (lambda (_server request)
        (pcase (alist-get 'type request)
          ("init" '((context_id . "ctx-1")))
          ("convert"
           (pcase (alist-get 'body request)
             ("valid" '((candidates . [((text . "柿ABC")
                                       (score . 1)
                                       (segments . [((text . "柿") (source . "かき"))
                                                    ((text . "ABC") (source . "ABC"))]))])
                        (next_cursor . :null)))
             ("invalid" '((candidates . [((text . "柿ABC")
                                         (score . 1)
                                         (segments . [((text . "柿"))]))])
                          (next_cursor . :null)))
             (_ '((error . ((code . "invalid_request")
                            (message . "unexpected")))))))
          (_ '((error . ((code . "invalid_request")
                         (message . "unexpected")))))))
    (riqi-client-test--with-session session
        (riqi-test-server-socket server)
      (should (equal (riqi-client-init session :timeout 2) "ctx-1"))
      (let ((response (riqi-client-convert session "ctx-1" "valid" :timeout 2)))
        (let ((segments (alist-get 'segments
                                   (car (alist-get 'candidates response)))))
          (should (equal (mapcar (lambda (segment)
                                   (alist-get 'source segment))
                                 segments)
                         '("かき" "ABC")))))
      (should-error (riqi-client-convert session "ctx-1" "invalid" :timeout 2)
                    :type 'riqi-client-protocol-error))))

(provide 'riqi-client-test)
;;; riqi-client-test.el ends here
