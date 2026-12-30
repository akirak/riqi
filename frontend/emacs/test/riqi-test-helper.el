;;; riqi-test-helper.el --- Test helpers for riqi.el -*- lexical-binding: t -*-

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

;;; Commentary:

;; An in-process fake Riqi server speaking the version 1 NDJSON protocol over
;; a temporary UNIX socket, for ERT tests.

;;; Code:

(require 'cl-lib)
(require 'json)
(require 'subr-x)

(cl-defstruct (riqi-test-server (:constructor riqi-test--make-server)
                                (:copier nil))
  dir
  socket
  process
  handler
  requests
  connections
  counter)

(defun riqi-test-server-start (&optional handler)
  "Start a fake Riqi server and return its server object.

HANDLER is called with (SERVER REQUEST) for each line received.  It returns a
response alist, `:close' to close the connection without responding, `:ignore'
to send nothing, or `(:raw . STRING) to send raw bytes."
  (let* ((dir (make-temp-file "riqi-test-" t))
         (socket (expand-file-name "riqi.sock" dir))
         (server (riqi-test--make-server
                  :dir dir
                  :socket socket
                  :handler (or handler #'riqi-test-default-handler)
                  :requests nil
                  :connections nil
                  :counter 0)))
    (setf (riqi-test-server-process server)
          (make-network-process
           :name (format "riqi-test-server-%s" (file-name-nondirectory dir))
           :server t
           :family 'local
           :service socket
           :coding 'utf-8
           :noquery t
           :filter (lambda (proc output)
                     (riqi-test-server--filter server proc output))
           :sentinel #'ignore))
    server))

(defun riqi-test-server-stop (server)
  "Stop SERVER and remove its temporary directory."
  (when (riqi-test-server-p server)
    (dolist (proc (riqi-test-server-connections server))
      (when (and (processp proc) (process-live-p proc))
        (delete-process proc)))
    (let ((proc (riqi-test-server-process server)))
      (when (and (processp proc) (process-live-p proc))
        (delete-process proc)))
    (setf (riqi-test-server-process server) nil)
    (let ((dir (riqi-test-server-dir server)))
      (when (and dir (file-directory-p dir))
        (delete-directory dir t))
      (setf (riqi-test-server-dir server) nil)))
  nil)

(defun riqi-test-server-last-request (server)
  "Return the most recent request received by SERVER."
  (car (last (riqi-test-server-requests server))))

(defun riqi-test-server--filter (server proc output)
  (unless (memq proc (riqi-test-server-connections server))
    (push proc (riqi-test-server-connections server)))
  (let* ((previous (or (process-get proc 'riqi-test-incomplete) ""))
         (combined (concat previous output))
         (start 0)
         pos)
    (while (setq pos (string-search "\n" combined start))
      (let ((line (substring combined start pos)))
        (unless (string-empty-p line)
          (riqi-test-server--handle-line server proc line)))
      (setq start (1+ pos)))
    (process-put proc 'riqi-test-incomplete (substring combined start))))

(defun riqi-test-server--handle-line (server proc line)
  (let* ((request (json-parse-string line
                                     :object-type 'alist
                                     :array-type 'list
                                     :null-object :null
                                     :false-object :false))
         (_ (setf (riqi-test-server-requests server)
                  (append (riqi-test-server-requests server)
                          (list request))))
         (response (funcall (riqi-test-server-handler server) server request)))
    (cond
     ((eq response :close)
      (delete-process proc))
     ((eq response :ignore)
      nil)
     ((and (consp response) (eq (car response) :raw))
      (process-send-string proc (cdr response)))
     (t
      (process-send-string proc (concat (json-serialize response) "\n"))))))

(defun riqi-test-default-handler (server request)
  "Return a minimal valid response for REQUEST."
  (pcase (alist-get 'type request)
    ("init"
     (let ((n (cl-incf (riqi-test-server-counter server))))
       (list (cons 'context_id (format "ctx-%d" n)))))
    ("set_description"
     '((ok . t)))
    ("convert"
     (let ((body (alist-get 'body request)))
       (list (cons 'candidates
                   (vector (list (cons 'text body)
                                 (cons 'score 1))))
             (cons 'next_cursor :null))))
    (_
     (list (cons 'error
                 (list (cons 'code "invalid_request")
                       (cons 'message (format "unknown request type: %s"
                                              (alist-get 'type request)))))))))

(defmacro riqi-test-with-server (server-var handler &rest body)
  "Run BODY with SERVER-VAR bound to a fake Riqi server using HANDLER."
  (declare (indent 2))
  `(let ((,server-var (riqi-test-server-start ,handler)))
     (unwind-protect
         (progn ,@body)
       (riqi-test-server-stop ,server-var))))

(provide 'riqi-test-helper)
;;; riqi-test-helper.el ends here
