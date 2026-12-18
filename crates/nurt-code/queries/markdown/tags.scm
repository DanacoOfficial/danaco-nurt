; Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
; Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
; https://github.com/DanacoOfficial | support@danaco-group.pl
;
; Module:           crates/nurt-code/queries/markdown/tags.scm
; Responsibility:   Query of the symbols defined in Markdown sources.
; Dependencies:     none
; Author:           Danaco Official
; Version:          0.1.13, 2026-11-27
; License:          see the LICENSE file or https://www.danaco-group.pl

(section (atx_heading heading_content: (inline) @name)) @definition.module
(section (setext_heading heading_content: (paragraph) @name)) @definition.module

; Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
; Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
; Support: support@danaco-group.pl
