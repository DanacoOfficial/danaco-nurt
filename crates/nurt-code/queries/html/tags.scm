; Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
; Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
; https://github.com/DanacoOfficial | support@danaco-group.pl
;
; Module:           crates/nurt-code/queries/html/tags.scm
; Responsibility:   Query of the symbols defined in HTML sources.
; Dependencies:     none
; Author:           Danaco Official
; Version:          0.1.12, 2026-11-27
; License:          see the LICENSE file or https://www.danaco-group.pl

((element
   (start_tag
     (attribute
       (attribute_name) @_attribute
       (quoted_attribute_value (attribute_value) @name)))) @definition.field
  (#eq? @_attribute "id"))

; Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
; Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
; Support: support@danaco-group.pl
