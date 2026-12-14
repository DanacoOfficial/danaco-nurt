// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           bindings/go/schema_test.go
// Responsibility:   Source file bindings/go/schema_test.go.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-27
// License:          see the LICENSE file or https://www.danaco-group.pl

package nurt

import (
	"encoding/json"
	"errors"
	"io/fs"
	"os"
	"path/filepath"
	"reflect"
	"slices"
	"strings"
	"testing"
)

// The variable names the directory of the published JSON schemas. By
// default the schemas are read from the repository that contains the module.
const specDirEnv = "NURT_SPEC_DIR"

var defaultSpecDir = filepath.Join("..", "..", "spec", "schemas")

type schemaNode struct {
	Properties map[string]*schemaNode `json:"properties"`
	Defs       map[string]*schemaNode `json:"$defs"`
	Enum       []string               `json:"enum"`
}

func loadSchema(t *testing.T, name string) *schemaNode {
	t.Helper()
	dir := os.Getenv(specDirEnv)
	if dir == "" {
		dir = defaultSpecDir
	}
	raw, err := os.ReadFile(filepath.Join(dir, name))
	if errors.Is(err, fs.ErrNotExist) {
		t.Skipf("schema %s not found in %s; set %s", name, dir, specDirEnv)
	}
	if err != nil {
		t.Fatal(err)
	}
	var s schemaNode
	if err := json.Unmarshal(raw, &s); err != nil {
		t.Fatalf("%s: %v", name, err)
	}
	return &s
}

func jsonNames(v any) []string {
	var names []string
	rt := reflect.TypeOf(v)
	for i := range rt.NumField() {
		f := rt.Field(i)
		tag := f.Tag.Get("json")
		name, _, _ := strings.Cut(tag, ",")
		if !f.IsExported() || name == "-" || name == "" {
			continue
		}
		names = append(names, name)
	}
	return names
}

func keys(m map[string]*schemaNode) []string {
	var out []string
	for k := range m {
		out = append(out, k)
	}
	slices.Sort(out)
	return out
}

func sorted(s []string) []string {
	out := slices.Clone(s)
	slices.Sort(out)
	return out
}

func expectSame(t *testing.T, what string, got, want []string) {
	t.Helper()
	if !slices.Equal(sorted(got), sorted(want)) {
		t.Errorf("%s: binding has %v, schema has %v", what, sorted(got), sorted(want))
	}
}

func expectSubset(t *testing.T, what string, got []string, schema map[string]*schemaNode) {
	t.Helper()
	for _, name := range got {
		if _, ok := schema[name]; !ok {
			t.Errorf("%s: field %q is not in the schema", what, name)
		}
	}
}

// defNode returns the definition of the schema with the given name and stops
// the test when the schema has no such definition.
func defNode(t *testing.T, s *schemaNode, name string) *schemaNode {
	t.Helper()
	node, ok := s.Defs[name]
	if !ok || node == nil {
		t.Fatalf("schema has no definition %q", name)
		return &schemaNode{}
	}
	return node
}

// propNode returns the property with the given name and stops the test when
// the properties have no such entry.
func propNode(t *testing.T, properties map[string]*schemaNode, name string) *schemaNode {
	t.Helper()
	node, ok := properties[name]
	if !ok || node == nil {
		t.Fatalf("schema has no property %q", name)
		return &schemaNode{}
	}
	return node
}

func TestRequestTypesMatchSchema(t *testing.T) {
	s := loadSchema(t, "nurt-request-1.schema.json")
	expectSame(t, "request envelope", append(jsonNames(Request{}), "nurt"), keys(s.Properties))
	expectSame(t, "options", append(jsonNames(Options{}), "timeout"), keys(defNode(t, s, "options").Properties))
	expectSame(t, "variant", []string{string(VariantA), string(VariantB), string(VariantC)}, propNode(t, s.Properties, "variant").Enum)
	expectSame(t, "format", []string{string(FormatText), string(FormatJSON), string(FormatMarkdown), string(FormatCompact)}, defNode(t, s, "format").Enum)
	opts := defNode(t, s, "options").Properties
	expectSame(t, "verbosity", []string{string(VerbosityQuiet), string(VerbosityNormal), string(VerbosityDetailed)}, propNode(t, opts, "verbosity").Enum)
	expectSame(t, "diff", []string{string(DiffNone), string(DiffStat), string(DiffUnified)}, propNode(t, opts, "diff").Enum)
	expectSame(t, "privilege", []string{string(PrivilegeAccount), string(PrivilegeElevated), string(PrivilegeAuto)}, propNode(t, opts, "privilege").Enum)
	expectSame(t, "response", jsonNames(Response{}), keys(defNode(t, s, "response").Properties))
	expectSame(t, "rendered", jsonNames(Rendered{}), keys(defNode(t, s, "rendered").Properties))
	expectSame(t, "rendered format", []string{string(FormatText), string(FormatMarkdown), string(FormatCompact)}, propNode(t, defNode(t, s, "rendered").Properties, "format").Enum)
	if t.Failed() {
		t.FailNow()
	}
}

func TestReportTypesMatchSchema(t *testing.T) {
	s := loadSchema(t, "nurt-report-1.schema.json")
	expectSubset(t, "report", jsonNames(Report{}), s.Properties)
	errSchema := defNode(t, s, "error")
	expectSubset(t, "language error", jsonNames(LanguageError{}), errSchema.Properties)
	expectSubset(t, "position", jsonNames(Position{}), propNode(t, errSchema.Properties, "at").Properties)
	statuses := []string{
		string(ReportOK), string(ReportPlanned), string(ReportRunning),
		string(ReportPartial), string(ReportRolledBack), string(ReportFailed),
	}
	expectSame(t, "report status", statuses, defNode(t, s, "status").Enum)
	if t.Failed() {
		t.FailNow()
	}
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
