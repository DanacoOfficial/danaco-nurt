// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-help::summaries
// Responsibility:   Polish one-sentence summaries of the command forms and of the groups of the catalog.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Polish one-sentence summaries of the command forms and of the groups of the
//! catalog.
//!
//! The catalog (`catalog/*.toml`) is written in English. It holds one summary
//! for each command, each command form and each group. The Polish summary of a
//! command is the summary of the Polish translation of its page
//! (`website/translations/pl/docs/commands`), which [`crate::catalog::Catalog::summary`]
//! gives; the pages have no text for a form or for a group, so those two
//! summaries are kept here. Names of commands, parameters and values stay
//! English in the text; only the sentence is translated. A form or a group
//! without an entry keeps its English summary, and the tests fail until the
//! tables have an entry for every form and every group of the catalog.

use nurt_contracts::envelope::Language;

/// Polish summary of each command form, by command name and form name.
pub const FORMS: &[(&str, &str, &str)] = &[
    (
        "code.references",
        "source",
        "Znajduje odwołania do symbolu w danym położeniu w path albo o nazwie podanej w symbol w path (pliku albo katalogu projektu).",
    ),
    (
        "code.references",
        "stage",
        "Znajduje odwołania do każdego symbolu z wejścia.",
    ),
    (
        "code.rename",
        "stage",
        "Zmienia nazwę każdego symbolu z wejścia.",
    ),
    (
        "code.rename",
        "source",
        "Zmienia nazwę symbolu w danym położeniu w path albo o nazwie podanej w symbol.",
    ),
    ("read", "source", "Odczytuje podane pliki lub cele."),
    ("read", "stage", "Odczytuje pliki z wpisów wejściowych."),
    ("lines", "source", "Produkuje wiersze podanego pliku."),
    (
        "lines",
        "stage",
        "Produkuje wiersze plików lub zawartości z wejścia.",
    ),
    ("search", "source", "Przeszukuje podane pliki i katalogi."),
    (
        "search",
        "stage",
        "Przeszukuje pliki, zawartość lub wiersze z wejścia.",
    ),
    ("replace", "source", "Zastępuje wzorzec w podanych plikach."),
    (
        "replace",
        "matches",
        "Zastępuje tekst dopasowań, węzłów składni lub elementów dokumentu z wejścia.",
    ),
    (
        "replace",
        "lines",
        "Zastępuje wzorzec w wierszach lub zawartości z wejścia.",
    ),
    ("insert", "source", "Wstawia tekst do podanego pliku."),
    (
        "insert",
        "stage",
        "Wstawia tekst w wierszach, dopasowaniach, węzłach lub plikach z wejścia.",
    ),
    ("copy", "source", "Kopiuje podane ścieżki."),
    ("copy", "stage", "Kopiuje wpisy z wejścia."),
    ("move", "source", "Przenosi podane ścieżki."),
    ("move", "stage", "Przenosi wpisy z wejścia."),
    ("remove", "source", "Usuwa podane ścieżki."),
    (
        "remove",
        "stage",
        "Usuwa wpisy, wiersze, dopasowania, elementy, węzły lub zadania z wejścia.",
    ),
    ("erase", "source", "Trwale usuwa podane ścieżki."),
    ("erase", "stage", "Trwale usuwa wpisy z wejścia."),
    ("rename", "source", "Zmienia nazwę podanego wpisu."),
    ("rename", "stage", "Zmienia nazwy wpisów z wejścia."),
    ("attributes", "source", "Zmienia podane wpisy."),
    ("attributes", "stage", "Zmienia wpisy z wejścia."),
    ("set", "source", "Ustawia klucze dokumentu podanego w path."),
    (
        "set",
        "stage",
        "Ustawia wartość każdego elementu odczytanego przez poprzedzające read z key.",
    ),
    (
        "query",
        "stage",
        "Stosuje filtr do dokumentów, wartości lub treści odpowiedzi z wejścia.",
    ),
    (
        "query",
        "source",
        "Stosuje filtr do dokumentu podanego w path.",
    ),
    ("diff", "source", "Porównuje dwa pliki podane w from i to."),
    (
        "diff",
        "stage",
        "Porównuje każdy plik lub zawartość z wejścia z against.",
    ),
];

/// Polish summary of each group, by group name.
pub const GROUPS: &[(&str, &str)] = &[
    (
        "administration",
        "Usługi systemowe, dostawca rejestru, CIM, zapora sieciowa, trasy, DNS i zegar.",
    ),
    ("archive", "Archiwa i kompresja."),
    (
        "code",
        "Symbole kodu źródłowego, definicje, odwołania, diagnostyka, zmiana nazw i profil repozytorium.",
    ),
    (
        "core",
        "Polecenia podstawowe dla plików, tekstu, rekordów, programów, logu, kosza i pomocy.",
    ),
    (
        "defender",
        "Microsoft Defender: stan, skanowanie, aktualizacja sygnatur i wykluczenia przez WMI.",
    ),
    (
        "directory",
        "Active Directory i katalogi LDAP: użytkownicy, grupy, komputery i jednostki organizacyjne.",
    ),
    (
        "documents",
        "Dokumenty strukturalne według kluczy oraz bazy danych SQLite.",
    ),
    ("git", "Repozytoria Git."),
    (
        "hyperv",
        "Maszyny wirtualne, punkty kontrolne, wirtualne dyski twarde i przełączniki Hyper-V przez WMI.",
    ),
    (
        "iis",
        "Internet Information Services: witryny, pule aplikacji, powiązania, aplikacje, katalogi wirtualne i ich stan.",
    ),
    (
        "log",
        "Liczba wpisów logu operacji, jego najstarszy wpis i zakres.",
    ),
    ("session", "Zmiany, znaczniki i podsumowanie sesji."),
    (
        "trash",
        "Zarządzanie koszem: jego miejscem, limitami, przypiętymi wpisami i zwalnianiem wpisów.",
    ),
    (
        "network",
        "Żądania HTTP, pobieranie, rozwiązywanie nazw, ping i interfejsy sieciowe.",
    ),
    ("notebook", "Komórki notebooków Jupyter."),
    ("package", "Systemowe menedżery pakietów."),
    (
        "program",
        "Programy zainstalowane w systemie: wyszukiwanie, przeglądanie i opisy.",
    ),
    (
        "remote",
        "Programy uruchamiane na innym hoście przez ssh lub WinRM.",
    ),
    (
        "sandbox",
        "Warstwy uruchomień z kopiowaniem przy zapisie: sprawdzenie możliwości hosta.",
    ),
    ("schedule", "Harmonogramy potoków."),
    (
        "system",
        "Procesy, porty, dyski, host, środowisko, dzienniki systemowe i wstrzymywanie procesów.",
    ),
    (
        "text",
        "Różnice, łatki, skróty, kodowania, wyrażenia i operacje na rekordach.",
    ),
    (
        "verify",
        "Testy i analiza kodu przez typowane nakładki na frameworki testowe i analizatory.",
    ),
];

/// Summary of a form of a command in a language: the Polish text of [`FORMS`]
/// for [`Language::Pl`] when the table has an entry, `english` otherwise.
#[must_use]
pub fn form<'a>(command: &str, form: &str, english: &'a str, language: Language) -> &'a str {
    match language {
        Language::Pl => FORMS
            .iter()
            .find_map(|(name, key, polish)| (*name == command && *key == form).then_some(*polish))
            .unwrap_or(english),
        _ => english,
    }
}

/// Summary of a group in a language: the Polish text of [`GROUPS`] for
/// [`Language::Pl`] when the table has an entry, `english` otherwise.
#[must_use]
pub fn group<'a>(name: &str, english: &'a str, language: Language) -> &'a str {
    match language {
        Language::Pl => GROUPS
            .iter()
            .find_map(|(group, polish)| (*group == name).then_some(*polish))
            .unwrap_or(english),
        _ => english,
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
