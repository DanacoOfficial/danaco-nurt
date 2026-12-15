; Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
; Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
; https://github.com/DanacoOfficial | support@danaco-group.pl
;
; Module:           editors/tree-sitter-nurt/queries/injections.scm
; Responsibility:   Injection query of the Nurt grammar for tree-sitter editors.
; Dependencies:     none
; Author:           Danaco Official
; Version:          0.1.11, 2026-11-27
; License:          see the LICENSE file or https://www.danaco-group.pl

((regex_pattern) @injection.content
  (#set! injection.language "regex")
  (#offset! @injection.content 0 1 0 -1))

; Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
; Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
; Support: support@danaco-group.pl
