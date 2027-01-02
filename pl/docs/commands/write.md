---
command: write
group: core
summary: Zapisuje tekst, bajty lub rekordy do pliku.
since: 0.1.0
---
<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/write.md -->
<!-- Responsibility:   Documents write.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# write

<a id="synopsis"></a>

## Składnia

```text
write [<path>] [<text>] (path: <path> | files: <list<map<any>>>) [name: value]...
```

<a id="description"></a>

## Opis

`write` zapisuje jeden plik albo partię plików podanych w `files` w jednej
transakcji: zapisane są wszystkie pliki albo żaden. Zawartością jest `text`,
zawartość wskazana przez `from`, bajty `data` lub rekordy wejściowe. `size`
obcina lub rozszerza plik bez zawartości; `data` z `offset` zapisuje bajty w
miejscu. `data` przyjmuje literał bajtów, `b"MZ\x90\x00"`: drukowalne znaki
ASCII oraz sekwencje `\\`, `\"`, `\n`, `\r`, `\t`, `\0` i `\xNN` (dwie cyfry
szesnastkowe), po jednym bajcie. Tekst podany dla `data` kończy się błędem
`E_TYPE`, a jego `fix` to ten sam tekst zapisany jako `b"…"`.

`on_conflict: overwrite`, czyli parametr poleceń `copy` i `move`, jest
odczytywany jako `mode: overwrite`.

`mode` ma wartość `auto`, gdy nie został podany: brakujący plik jest tworzony,
a istniejący zastępowany, a wynik zawiera ostrzeżenie `overwrote_existing` z
rozmiarem zastąpionej zawartości; poprzednia zawartość jest przechowywana w
koszu jak przy `overwrite`. `create` kończy się błędem `E_EXISTS`, gdy
plik istnieje; `overwrite` zastępuje zawartość; `append` dodaje tekst na
końcu; `prepend` dodaje go na początku. Każdy tryb tworzy brakujący plik. `append`
dodaje tekst tak, jak jest, bez separatora: gdy ostatni wiersz pliku nie ma
końca wiersza, pierwszy wiersz tekstu łączy się z nim (`a\nb` i `c\n` dają
`a\nbc\n`; `ensure_newline` kończy tekst końcem wiersza), a raport liczy ten
wiersz jako zmieniony (`lines +1 −1`), a nie jako nowy.

Nowy plik jest w UTF-8 bez znacznika kolejności bajtów, z końcami wierszy
według klucza konfiguracji `text.new_file_line_ending` (domyślnie `lf`).
Istniejący plik zachowuje swoje kodowanie, znacznik kolejności bajtów i końce
wierszy, chyba że `encoding`, `bom` lub `line_ending` podają inne wartości;
tekst jest dopisywany w kodowaniu i z końcami wierszy pliku. Tekst zawierający
znak powrotu karetki (`\r`, jak w `"a\r\nb"`) jest zapisywany dokładnie tak, jak
został podany, z końcami wierszy, które ma: nie zmienia go ani konfiguracja, ani
końce wierszy pliku. `line_ending` w każdym przypadku konwertuje każdy koniec
wiersza tekstu. Znak, którego
kodowanie nie może przedstawić, kończy się błędem `E_ENCODING` w jego wierszu
i kolumnie, zanim cokolwiek zostanie zapisane, a poprawką jest wywołanie
`convert`.

Dowiązanie w ostatnim składniku `path` jest podążane: zapisywany jest plik,
który wskazuje, a dowiązanie pozostaje dowiązaniem. Katalog nigdy nie jest
zapisywany. Brakujące katalogi nadrzędne są tworzone, chyba że `parents` ma
wartość `false`; każdy z nich jest osobnym celem. Zawartość identyczna z
plikiem nie jest zapisywana i jest zgłaszana jako `unchanged`.

Przed pierwszą zmianą każdy cel jest sprawdzany jednokrotnie, a wszystkie
problemy są zgłaszane razem: ścieżka z nazwą dłuższą niż 255 bajtów (w systemie
Windows dłuższą niż 255 jednostek kodowych UTF-16, ścieżka dłuższa niż 32767
jednostek kodowych albo znak, którego Windows nie dopuszcza w nazwie), cel, który
istnieje lub go brakuje, katalog tam, gdzie oczekiwany jest plik, brakujący
katalog nadrzędny lub katalog bez prawa zapisu, plik tylko do odczytu, plik
używany przez inny proces (Windows) oraz plik, który się zmienił. Błąd niesie kod
najpoważniejszego problemu i wymienia każdy problem w swoim polu `problems`;
nic nie jest zmieniane. `mode: overwrite` nie nadpisuje pliku, który inny proces
zmienił po sporządzeniu planu: wywołanie kończy się błędem `E_STALE` i
wymienia te pliki. Wywołania, które dopisują do tego samego pliku w tym samym czasie, wykonują się
kolejno, więc każde `mode: append` bez `if_match` się udaje, a cofnięcie zna tekst
każdego z nich. Zmienna środowiska `NURT_CONFLICT` ustawiona na `force`
nadpisuje takie pliki; `if_match` nadal porównuje z etagiem, który wskazuje.

Rekordy wejściowe są zapisywane w `format`; `auto` podąża za rozszerzeniem
pliku (`.json`, `.yaml`, `.yml`, `.toml`, `.csv`, `.tsv`), w przeciwnym razie
`text`. `json` zapisuje tablicę obiektów z wcięciami; `csv` i `tsv` zapisują
wiersz nagłówka z nazwą każdego pola, a po nim jeden wiersz na rekord; `text`
zapisuje jeden wiersz na rekord, pole `text`, gdy rekord je ma, w przeciwnym
razie rekord jako zwięzły JSON. `yaml` i `toml` wymagają grupy documents.

Ścieżka `registry:/` zapisuje wartość rejestru w systemie Windows, typu
`value_type` (domyślnie `string`); `mode` to `auto` (wartość domyślna, która działa
jak `overwrite`), `create` lub `overwrite`.

Tekst zapisany do pliku znanego formatu jest sprawdzany po zapisie: format
dokumentu z grupy documents, w przeciwnym razie język z grupy code. Liczą się
tylko błędy składni, których poprzednia zawartość nie miała. Przy
`validate: reject` taki błąd wycofuje cały zapis z `E_ROLLED_BACK`; przy
`warn` jest zgłaszany jako ostrzeżenie, a zapis zostaje zachowany; `off`
pomija kontrolę. Bajty, rozmiary i wartości rejestru nie są sprawdzane, a bez
grup documents i code nic nie jest sprawdzane.

**Uprawnienie.** Pliki, których konto nie może zmieniać (`/etc/hosts`, pliki innych kont), są zapisywane z `privilege: elevated`. Wpis jest w koszu konta z właścicielem, grupą, trybem i kontrolą dostępu poprzedniej zawartości, konto ma dostęp do kopii, a `undo` przywraca je przez ten sam backend.

```nurt
write "/etc/hosts" "127.0.0.1 localhost\n" mode: append privilege: elevated
```

Przy `privilege: auto` etap działa z kontem i jest powtarzany jednokrotnie z `elevated`, gdy cel kończy się błędem `E_PERMISSION` lub `E_PRIVILEGE`.

Zapis na tekst istniejącego pliku pokazuje różnicę w rekordzie `change` tak jak
`edit`: `diff` zawiera fragmenty, najwyżej `report.diff_max_hunks`, a `added` i
`removed` liczą wiersze całej różnicy.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `path` | `path` | jeden z `target` | Plik do zapisu. |
| `text` | `text` | brak | Tekst do zapisu. |
| `mode` | `enum(auto\|create\|overwrite\|append\|prepend)` | `auto` | Tryb zapisu; auto tworzy brakujący plik i zastępuje istniejący z ostrzeżeniem, create kończy się błędem, gdy plik istnieje. |
| `from` | `pipeline \| stream<any> \| path` | brak | Potok, nazwany wynik lub plik, którego zawartość jest zapisywana. |
| `encoding` | `text` | `"auto"` | Kodowanie tekstu; auto zachowuje kodowanie istniejącego pliku. |
| `line_ending` | `enum(lf\|crlf\|cr\|keep)` | `keep` | Końce wierszy zapisywanego tekstu. |
| `bom` | `bool` | jak w istniejącym pliku | Zapisuje znacznik kolejności bajtów. |
| `parents` | `bool` | `true` | Tworzy brakujące katalogi nadrzędne. |
| `ensure_newline` | `bool` | `false` | Kończy plik końcem wiersza. |
| `format` | `enum(auto\|json\|yaml\|toml\|csv\|tsv\|text)` | `auto` | Serializacja zapisywanych rekordów; auto podąża za rozszerzeniem pliku. |
| `files` | `list<map<any>>` | jeden z `target` | Partia plików zapisywanych w jednej transakcji, każdy ze ścieżką, tekstem i opcjonalnym trybem. |
| `value_type` | `enum(string\|dword\|qword\|multi_string\|expand_string\|binary)` | brak | Typ wartości rejestru; tylko dla ścieżek registry:. |
| `file_mode` | `text` | brak | Uprawnienia nowego pliku, takie jak "0644"; tryb tylko do odczytu, taki jak "0444", jest nadawany po zapisaniu treści, więc plik powstaje z tym trybem. |
| `size` | `size` | brak | Obcina lub rozszerza plik do tego rozmiaru. |
| `data` | `bytes` | brak | Bajty do zapisu. |
| `offset` | `int` | brak | Przesunięcie w bajtach, od którego zapisywane są dane. |
| `validate` | `enum(off\|warn\|reject)` | `reject` | Wycofuje zapis, który dodaje nowy błąd składni do znanego formatu. |
| `if_match` | `text \| map<text>` | brak | Oczekiwany etag pliku albo mapa ze ścieżki na etag dla plików. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Forma | Wejście | Wyjście |
|---|---|---|
| default | `none`, `any` | `effect` |

<a id="effect"></a>

## Skutek

| Właściwość | Wartość |
|---|---|
| Kategoria | `change` |
| Skutek | `local` |
| Odwracalność | `reversible` |
| Implementacja | `builtin` |

<a id="examples"></a>

## Przykłady

Utworzenie pliku z trzema wierszami:

```nurt example
write "/home/user/app/Dockerfile" "FROM alpine:3.20\nRUN apk add --no-cache curl\nCMD [\"sh\"]\n" mode: create
```

```text expected
+ /home/user/app/Dockerfile
```

Dopisanie wiersza do istniejącego pliku o rozmiarze 120 bajtów:

```nurt example
write "/home/user/app/.gitignore" "dist/\n" mode: append
```

```text expected
120b → 126b
```

Zastąpienie pliku, który używa końców wierszy CRLF; nowy tekst je zachowuje:

```nurt example
write "/home/user/app/config.ini" "[main]\nport = 8080\n" mode: overwrite
```

Zapis tekstu zawierającego cudzysłowy bez ich uciekania, jako tekstu surowego
(`r#"…"#`), z domyślnym trybem `auto`:

```nurt example
write "/home/user/app/settings.json" r#"{"debug": false}"#
```

```text expected
+ /home/user/app/settings.json
```

Zapis bajtów, a nie tekstu, za pomocą literału bajtów; `\x90` i `\x00` to pojedyncze bajty:

```nurt example
write "/home/user/app/header.bin" data: b"MZ\x90\x00" mode: create
```

```text expected
+ /home/user/app/header.bin
```

Zapis dwóch plików w jednej transakcji; brakujący katalog `docs` jest tworzony:

```nurt example
write files: [{path: "/home/user/app/a.txt", text: "a\n"}, {path: "/home/user/app/docs/b.txt", text: "b\n"}] mode: create
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_MISSING_PARAM` | brak zarówno `path`, jak i `files` albo brak tekstu dla pliku, który ma treść | podaj plik do zapisu; `""` jako tekst opróżnia plik |
| `E_EXISTS` | `mode: create`, a plik istnieje | użyj `mode: overwrite` lub `mode: append` albo pomiń `mode` |
| `E_PARAM_CONFLICT` | dwa źródła zawartości, `path` z `files` albo `offset` bez `data` | podaj jedno źródło zawartości |
| `E_TYPE` | tekst podany dla `data` | zapisz tekst jako literał bajtów, `b"…"` |
| `E_ENCODING` | znak, którego kodowanie pliku nie może przedstawić | najpierw przekonwertuj plik do UTF-8 za pomocą `convert` albo podaj `encoding` |
| `E_STALE` | plik zmienił się po odczytaniu jego etagu lub po planie, także gdy jest nadpisywany z `mode: overwrite` | odczytaj plik ponownie i użyj nowego etagu albo nadpisz celowo za pomocą `NURT_CONFLICT=force` |
| `E_NOT_FOUND` | brakuje katalogu nadrzędnego, a `parents` ma wartość `false`, albo dowiązanie wskazuje brakujący wpis | ustaw `parents: true` lub utwórz cel |
| `E_INVALID_VALUE` | ścieżka jest katalogiem, `file_mode` nie jest ósemkowy albo `value_type` podano dla pliku | popraw wartość |
| `E_ROLLED_BACK` | zapisany tekst dodaje błąd składni, a `validate` ma wartość `reject` | popraw tekst lub przekaż `validate: warn` |
| `E_UNSUPPORTED` | `format: yaml` lub `toml` bez grupy documents | załaduj grupę lub użyj `format: json` |
| `E_OS_ONLY` | ścieżka `registry:/` poza systemem Windows | zapisuj zamiast tego pliki |
| `E_LIMIT` | plik odczytany na potrzeby zmiany jest większy niż limit tekstu | zapisz za pomocą `data` i `offset` albo `size` |

<a id="related"></a>

## Powiązane

`create`, `replace`, `insert`, `edit`, `convert`, `read`, `undo`.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
