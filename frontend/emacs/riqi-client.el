;;; riqi-client.el --- NDJSON client for the Riqi conversion server -*- lexical-binding: t -*-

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

;; Synchronous client for Riqi's version 1 protocol over a UNIX domain socket.
;; The protocol is newline-delimited UTF-8 JSON; one connection is one session
;; bound to one context, and requests run in strict lockstep.

;;; Code:

(require 'cl-lib)
(require 'json)
(require 'subr-x)

(defconst riqi-client-protocol-version 1
  "Riqi protocol version spoken by this client.")

(define-error 'riqi-client-error "Riqi client error")
(define-error 'riqi-client-api-error "Riqi API error" 'riqi-client-error)
(define-error 'riqi-client-transport-error "Riqi transport error" 'riqi-client-error)
(define-error 'riqi-client-protocol-error "Riqi protocol error" 'riqi-client-error)

(cl-defstruct (riqi-client-session (:constructor riqi-client--make-session)
                                   (:copier nil))
  socket
  process
  incomplete
  lines)

(defun riqi-client--filter (session output)
  "Collect complete NDJSON lines from OUTPUT into SESSION."
  (let* ((combined (concat (or (riqi-client-session-incomplete session) "")
                           output))
         (start 0)
         pos)
    (while (setq pos (string-search "\n" combined start))
      (let ((line (substring combined start pos)))
        (setf (riqi-client-session-lines session)
              (nconc (riqi-client-session-lines session) (list line)))
        (setq start (1+ pos))))
    (setf (riqi-client-session-incomplete session)
          (substring combined start))))

(defun riqi-client-open (socket)
  "Open and return a session connected to the UNIX socket at SOCKET."
  (let ((session (riqi-client--make-session :socket socket)))
    (condition-case err
        (let ((process (make-network-process
                        :name (format "riqi:%s" socket)
                        :family 'local
                        :service socket
                        :coding 'utf-8
                        :noquery t
                        :filter (lambda (_process output)
                                  (riqi-client--filter session output))
                        :sentinel #'ignore)))
          (setf (riqi-client-session-process session) process)
          session)
      (error
       (signal 'riqi-client-transport-error
               (list (format "failed to connect to %s: %s"
                             socket (error-message-string err))))))))

(defun riqi-client-live-p (session)
  "Return non-nil when SESSION has a live connection."
  (and (riqi-client-session-p session)
       (let ((process (riqi-client-session-process session)))
         (and (processp process) (process-live-p process)))))

(defun riqi-client-close (session)
  "Close SESSION and discard pending input."
  (when (riqi-client-session-p session)
    (let ((process (riqi-client-session-process session)))
      (when (and (processp process) (process-live-p process))
        (delete-process process)))
    (setf (riqi-client-session-process session) nil
          (riqi-client-session-incomplete session) ""
          (riqi-client-session-lines session) nil))
  nil)

(defun riqi-client-request (session request &optional timeout)
  "Send REQUEST as one JSON line on SESSION and return the parsed response.

TIMEOUT defaults to 5 seconds.  Signals `riqi-client-transport-error' on
connection failure or timeout, and `riqi-client-protocol-error' when the
server sends invalid JSON."
  (unless (riqi-client-live-p session)
    (signal 'riqi-client-transport-error (list "session is not connected")))
  (unless (null (riqi-client-session-lines session))
    (signal 'riqi-client-protocol-error
            (list "response arrived before a request was sent")))
  (let ((timeout (or timeout 5))
        (process (riqi-client-session-process session)))
    (condition-case err
        (process-send-string process (concat (json-serialize request) "\n"))
      (error
       (riqi-client-close session)
       (signal 'riqi-client-transport-error
               (list (format "failed to send request: %s"
                             (error-message-string err))))))
    (let ((deadline (+ (float-time) timeout))
          (line nil))
      (while (and (null line)
                  (< (float-time) deadline))
        (let ((queued (riqi-client-session-lines session)))
          (if queued
              (setq line (car queued))
            (unless (riqi-client-live-p session)
              (riqi-client-close session)
              (signal 'riqi-client-transport-error
                      (list "connection closed before response")))
            (accept-process-output process 0.05))))
      (when (null line)
        (let ((queued (riqi-client-session-lines session)))
          (if queued
              (setq line (car queued))
            (let ((alive (riqi-client-live-p session)))
              (riqi-client-close session)
              (signal 'riqi-client-transport-error
                      (list (if alive
                                (format "timed out after %s seconds waiting for response"
                                        timeout)
                              "connection closed before response")))))))
      (setf (riqi-client-session-lines session)
            (cdr (riqi-client-session-lines session)))
      (condition-case err
          (json-parse-string line
                             :object-type 'alist
                             :array-type 'list
                             :null-object nil
                             :false-object :false)
        (error
         (riqi-client-close session)
         (signal 'riqi-client-protocol-error
                 (list (format "invalid JSON response: %s"
                               (error-message-string err)))))))))

(defun riqi-client--check-response (response)
  "Signal `riqi-client-api-error' if RESPONSE carries a protocol error."
  (let ((error (and (consp response) (alist-get 'error response))))
    (when error
      (signal 'riqi-client-api-error
              (list (alist-get 'code error)
                    (alist-get 'message error)))))
  response)

(defun riqi-client--validate-convert-response (response)
  "Validate the candidate structure of RESPONSE."
  (unless (assq 'candidates response)
    (signal 'riqi-client-protocol-error
            (list "convert response is missing candidates")))
  (let ((candidates (alist-get 'candidates response)))
    (dolist (candidate candidates)
      (unless (and (listp candidate)
                   (stringp (alist-get 'text candidate)))
        (signal 'riqi-client-protocol-error
                (list "convert candidate is missing a text string")))
      (let ((segments (alist-get 'segments candidate)))
        (when segments
          (unless (listp segments)
            (signal 'riqi-client-protocol-error
                    (list "convert candidate segments must be a list")))
          (dolist (segment segments)
            (unless (and (listp segment)
                         (stringp (alist-get 'text segment))
                         (stringp (alist-get 'source segment)))
              (signal 'riqi-client-protocol-error
                      (list "convert candidate segment is missing a text or source string")))
            (let ((description (alist-get 'description segment)))
              (when (and description (not (stringp description)))
                (signal 'riqi-client-protocol-error
                        (list "convert candidate segment description must be a string"))))))))
    (let ((next-cursor (alist-get 'next_cursor response)))
      (unless (or (null next-cursor) (stringp next-cursor))
        (signal 'riqi-client-protocol-error
                (list "next_cursor must be a string or null")))))
  response)

(cl-defun riqi-client-init (session &key parent-context-id document-description
                                   default-source-language default-target-language
                                   timeout)
  "Initialize SESSION and return its new context ID.

PARENT-CONTEXT-ID, when non-nil, forks the new context from that parent.
DOCUMENT-DESCRIPTION, DEFAULT-SOURCE-LANGUAGE, and DEFAULT-TARGET-LANGUAGE
are passed through when non-nil."
  (let ((request (list (cons 'type "init")
                       (cons 'protocol_version riqi-client-protocol-version))))
    (when parent-context-id
      (setq request (append request
                            (list (cons 'parent_context_id parent-context-id)))))
    (when document-description
      (setq request (append request
                            (list (cons 'document_description
                                        document-description)))))
    (when default-source-language
      (setq request (append request
                            (list (cons 'default_source_language
                                        default-source-language)))))
    (when default-target-language
      (setq request (append request
                            (list (cons 'default_target_language
                                        default-target-language)))))
    (let* ((response (riqi-client--check-response
                      (riqi-client-request session request timeout)))
           (context-id (alist-get 'context_id response)))
      (unless (stringp context-id)
        (signal 'riqi-client-protocol-error
                (list "init response is missing context_id")))
      context-id)))

(defun riqi-client-set-description (session context-id description
                                           &optional timeout)
  "Set DESCRIPTION for CONTEXT-ID in SESSION.

DESCRIPTION is a string, or nil to clear it.  Return the response alist."
  (let* ((request (list (cons 'type "set_description")
                        (cons 'context_id context-id)
                        (cons 'description (if (null description) :null description))))
         (response (riqi-client--check-response
                    (riqi-client-request session request timeout))))
    (unless (eq (alist-get 'ok response) t)
      (signal 'riqi-client-protocol-error
              (list "set_description response is not ok")))
    response))

(cl-defun riqi-client-convert (session context-id body
                                     &key before after limit cursor
                                     source-language target-language timeout)
  "Convert BODY for CONTEXT-ID in SESSION and return the response alist.

BEFORE and AFTER are optional surrounding text.  LIMIT and CURSOR map to
the protocol's pagination fields."
  (let ((request (list (cons 'type "convert")
                       (cons 'context_id context-id)
                       (cons 'body body))))
    (when source-language
      (setq request (append request
                            (list (cons 'source_language source-language)))))
    (when target-language
      (setq request (append request
                            (list (cons 'target_language target-language)))))
    (when (or (and before (not (string-empty-p before)))
              (and after (not (string-empty-p after))))
      (setq request (append request
                            (list (cons 'surrounding_text
                                        (list (cons 'before (or before ""))
                                              (cons 'after (or after ""))))))))
    (when limit
      (setq request (append request (list (cons 'limit limit)))))
    (when cursor
      (setq request (append request (list (cons 'cursor cursor)))))
    (riqi-client--validate-convert-response
     (riqi-client--check-response
      (riqi-client-request session request timeout)))))

(provide 'riqi-client)
;;; riqi-client.el ends here
