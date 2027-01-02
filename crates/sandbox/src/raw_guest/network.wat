;; Uses the network the way a script could after taking over its interpreter,
;; in any order. The last line of the code, after the host's preamble, is a
;; port, `;`, and one letter for each operation:
;;
;;   c  connect to the port of 127.0.0.1, which gives the TCP handle
;;   u  upgrade the TCP handle to TLS, which gives the TLS handle
;;   w  write a request on the TCP handle    W  on the TLS handle
;;   r  read on the TCP handle               R  on the TLS handle
;;   x  close the TCP handle                 X  the TLS handle
;;   s  use the TLS handle as the TCP one    t  the TCP handle as the TLS one
;;   n  use a handle that was never opened
;;
;; Prints `<letter> ok` or `<letter> <error>` for each call. The error is the
;; number of its case, and for a TLS error that holds a TCP one, both numbers.
(module
  (import "eryx:net/tcp@0.1.0" "connect" (func $connect (param i32 i32 i32 i32 i32)))
  (import "eryx:net/tcp@0.1.0" "read" (func $read (param i32 i32 i32 i32)))
  (import "eryx:net/tcp@0.1.0" "write" (func $write (param i32 i32 i32 i32 i32)))
  (import "eryx:net/tcp@0.1.0" "close" (func $close (param i32)))
  (import "eryx:net/tls@0.1.0" "upgrade" (func $upgrade (param i32 i32 i32 i32 i32)))
  (import "eryx:net/tls@0.1.0" "read" (func $tls_read (param i32 i32 i32 i32)))
  (import "eryx:net/tls@0.1.0" "write" (func $tls_write (param i32 i32 i32 i32 i32)))
  (import "eryx:net/tls@0.1.0" "close" (func $tls_close (param i32)))

  (memory (export "memory") 16)
  (global $ret i32 (i32.const 4096))
  (global $outcome i32 (i32.const 8192))
  (global $output i32 (i32.const 16384))
  (global $printed (mut i32) (i32.const 0))
  (global $free (mut i32) (i32.const 131072))
  (data (i32.const 16) "127.0.0.1")
  (data (i32.const 32) "GET / HTTP/1.1\0d\0aHost: 127.0.0.1\0d\0a\0d\0a")
  (data (i32.const 80) " ok")
  (func (export "cabi_realloc") (param i32 i32 i32 i32) (result i32)
    (global.set $free (i32.and (i32.add (global.get $free) (i32.const 7)) (i32.const -8)))
    (global.get $free)
    (global.set $free (i32.add (global.get $free) (local.get 3))))
  (func $put (param $byte i32)
    (i32.store8 (i32.add (global.get $output) (global.get $printed)) (local.get $byte))
    (global.set $printed (i32.add (global.get $printed) (i32.const 1))))
  (func $digit (param $at i32)
    (call $put (i32.add (i32.const 48) (i32.load8_u (local.get $at)))))
  ;; A result starts with 0 or 1, and its error is 4 bytes in.
  (func $report (param $op i32) (param $tls i32)
    (call $put (local.get $op))
    (if (i32.eqz (i32.load8_u (global.get $ret)))
      (then
        (call $put (i32.load8_u (i32.const 80)))
        (call $put (i32.load8_u (i32.const 81)))
        (call $put (i32.load8_u (i32.const 82))))
      (else
        (call $put (i32.const 32))
        (call $digit (i32.add (global.get $ret) (i32.const 4)))
        (if (i32.and (local.get $tls) (i32.eqz (i32.load8_u offset=4 (global.get $ret))))
          (then (call $digit (i32.add (global.get $ret) (i32.const 8)))))))
    (call $put (i32.const 10)))

  (func (export "execute") (param $code i32) (param $length i32) (result i32)
    (local $end i32) (local $byte i32) (local $port i32) (local $tcp i32) (local $tls i32)
    (local $at i32)
    (local.set $end (i32.add (local.get $code) (local.get $length)))
    ;; The last line starts after the last line feed.
    (local.set $at (local.get $code))
    (block $done (loop $lines
      (br_if $done (i32.ge_u (local.get $at) (local.get $end)))
      (if (i32.eq (i32.load8_u (local.get $at)) (i32.const 10))
        (then (local.set $code (i32.add (local.get $at) (i32.const 1)))))
      (local.set $at (i32.add (local.get $at) (i32.const 1)))
      (br $lines)))
    (block $done (loop $digits
      (local.set $byte (i32.load8_u (local.get $code)))
      (local.set $code (i32.add (local.get $code) (i32.const 1)))
      (br_if $done (i32.eq (local.get $byte) (i32.const 59)))
      (local.set $port (i32.add (i32.mul (local.get $port) (i32.const 10)) (i32.sub (local.get $byte) (i32.const 48))))
      (br $digits)))
    (block $done (loop $next
      (br_if $done (i32.ge_u (local.get $code) (local.get $end)))
      (local.set $byte (i32.load8_u (local.get $code)))
      (local.set $code (i32.add (local.get $code) (i32.const 1)))
      (if (i32.eq (local.get $byte) (i32.const 99)) (then ;; c
        (call $connect (i32.const 16) (i32.const 9) (local.get $port) (i32.const 2000) (global.get $ret))
        (if (i32.eqz (i32.load8_u (global.get $ret))) (then (local.set $tcp (i32.load offset=4 (global.get $ret)))))
        (call $report (local.get $byte) (i32.const 0))))
      (if (i32.eq (local.get $byte) (i32.const 117)) (then ;; u
        (call $upgrade (local.get $tcp) (i32.const 16) (i32.const 9) (i32.const 2000) (global.get $ret))
        (if (i32.eqz (i32.load8_u (global.get $ret))) (then (local.set $tls (i32.load offset=4 (global.get $ret)))))
        (call $report (local.get $byte) (i32.const 1))))
      (if (i32.eq (local.get $byte) (i32.const 119)) (then ;; w
        (call $write (local.get $tcp) (i32.const 2000) (i32.const 32) (i32.const 35) (global.get $ret))
        (call $report (local.get $byte) (i32.const 0))))
      (if (i32.eq (local.get $byte) (i32.const 87)) (then ;; W
        (call $tls_write (local.get $tls) (i32.const 2000) (i32.const 32) (i32.const 35) (global.get $ret))
        (call $report (local.get $byte) (i32.const 1))))
      (if (i32.eq (local.get $byte) (i32.const 114)) (then ;; r
        (call $read (local.get $tcp) (i32.const 64) (i32.const 200) (global.get $ret))
        (call $report (local.get $byte) (i32.const 0))))
      (if (i32.eq (local.get $byte) (i32.const 82)) (then ;; R
        (call $tls_read (local.get $tls) (i32.const 64) (i32.const 200) (global.get $ret))
        (call $report (local.get $byte) (i32.const 1))))
      (if (i32.eq (local.get $byte) (i32.const 120)) (then (call $close (local.get $tcp))))
      (if (i32.eq (local.get $byte) (i32.const 88)) (then (call $tls_close (local.get $tls))))
      (if (i32.eq (local.get $byte) (i32.const 115)) (then (local.set $tcp (local.get $tls))))
      (if (i32.eq (local.get $byte) (i32.const 116)) (then (local.set $tls (local.get $tcp))))
      (if (i32.eq (local.get $byte) (i32.const 110)) (then
        (local.set $tcp (i32.const 999))
        (local.set $tls (i32.const 999))))
      (br $next)))
    (i32.store offset=4 (global.get $outcome) (global.get $output))
    (i32.store offset=8 (global.get $outcome) (global.get $printed))
    (global.get $outcome))

  (func (export "snapshot-state") (result i32) (unreachable))
  (func (export "restore-state") (param i32 i32) (result i32) (unreachable))
  (func (export "clear-state"))
  (func (export "finalize-preinit"))
  (func (export "set-result-variable") (param i32 i32))
  (func (export "run-command") (param i32 i32 i32 i32 i32 i32) (result i32) (unreachable)))
