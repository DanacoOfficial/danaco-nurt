// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           bindings/go/library_nocgo.go
// Responsibility:   Source file bindings/go/library_nocgo.go.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-27
// License:          see the LICENSE file or https://www.danaco-group.pl

//go:build !nurt_cgo

package nurt

// newLibraryBackend reports that the library backend is not built.
func newLibraryBackend(ClientOptions) (backend, error) {
	return nil, newError(StatusArg, "the library backend is not built in; build with -tags nurt_cgo and libnurt registered with pkg-config", nil)
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
