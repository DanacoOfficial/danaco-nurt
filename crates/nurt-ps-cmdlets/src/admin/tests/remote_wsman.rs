// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::admin::tests::remote_wsman
// Responsibility:   Test of the account and the authentication of a WS-Management connection.
// Dependencies:     crate::admin::remote_wsman
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

/// The domain is split from the name, and `-Authentication` chooses between a
/// user name and password and NTLM.
#[test]
fn the_account_is_split_and_the_authentication_is_chosen() {
    assert_eq!(
        split_account("CORP\\ann".to_owned()),
        ("CORP".to_owned(), "ann".to_owned())
    );
    assert_eq!(
        split_account("ann@corp.example".to_owned()),
        (String::new(), "ann@corp.example".to_owned())
    );
    let login = || Login {
        user: "ann".to_owned(),
        domain: "CORP".to_owned(),
        password: "pw".to_owned(),
    };
    assert_eq!(
        auth_of(login(), Some("basic")),
        Auth::Basic {
            user: "CORP\\ann".to_owned(),
            password: "pw".to_owned()
        }
    );
    assert!(matches!(auth_of(login(), None), Auth::Ntlm { .. }));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
