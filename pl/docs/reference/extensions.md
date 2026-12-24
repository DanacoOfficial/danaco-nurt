<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/reference/extensions.md -->
<!-- Responsibility:   Reference of extensions: the directory and manifest that add commands, document formats and grammars. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-21 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

<a id="extensions"></a>

# Rozszerzenia

Rozszerzenia dodają do Danaco Nurt polecenia, formaty dokumentów i gramatyki bez
zmiany programu. Rozszerzenie to katalog z manifestem `nurt-ext.toml` i
komponentem WebAssembly albo, gdy konfiguracja na to pozwala, biblioteką
natywną.

<a id="extension-directory"></a>

## Katalog rozszerzeń

| Element | Wartość |
|---|---|
| Klucz konfiguracji | `ext.dir` (ciąg znaków, ścieżka) |
| Zmienna środowiskowa | `NURT_EXT_DIR` |
| Wartość domyślna | `ext` w katalogu konfiguracji |
| Wartość względna | rozwiązywana względem katalogu konfiguracji |
| Układ | jeden podkatalog na rozszerzenie, nazwany jak rozszerzenie |

Klucz `ext.native` (wartość logiczna, domyślnie `false`) zezwala na natywne
biblioteki rozszerzeń. Biblioteki natywne są dostępne wyłącznie w kompilacjach
z funkcją `native`.

<a id="installation-removal-and-listing"></a>

## Instalacja, usuwanie i listowanie

| Operacja | Zachowanie | Błędy |
|---|---|---|
| install | Odczytuje i sprawdza manifest katalogu źródłowego, sprawdza, czy istnieje każdy wymieniony w nim plik, kopiuje katalog do `<ext.dir>/<name>` przez katalog tymczasowy i przełącza go przez zmianę nazwy. Zainstalowana wersja jest zastępowana wyłącznie na żądanie. | `E_CATALOG` (odrzucony manifest), `E_NOT_FOUND` (brak manifestu lub wymienionego pliku), `E_EXISTS` (zainstalowane, nie zażądano zastąpienia), `E_UNSUPPORTED` (dowiązanie symboliczne lub plik specjalny w źródle, niedozwolone rozszerzenie natywne), `E_INVALID_VALUE` (katalog źródłowy zawiera `<ext.dir>`), `E_IO` |
| remove | Usuwa `<ext.dir>/<name>`, niezależnie od tego, czy nadaje się do użycia. | `E_INVALID_VALUE` (nieprawidłowa nazwa), `E_NOT_FOUND`, `E_IO` |
| list | Wymienia każdy podkatalog `ext.dir` w kolejności nazw wraz z nazwą, katalogiem, wersją, wersją API, rodzajem i pełnymi nazwami poleceń. Rozszerzenie, które nie nadaje się do użycia, jest wymieniane ze składnikiem `problem`. | `E_IO` |

Przerwana instalacja pozostawia poprzednią wersję na miejscu. Katalogi, których
nazwy zaczynają się od `.`, są obszarami tymczasowymi i nie są wymieniane;
każda instalacja używa własnego katalogu tymczasowego, więc instalacje jednego
rozszerzenia nie nadpisują nawzajem swoich kopii.

<a id="packages"></a>

## Pakiety

`nurt ext` instaluje rozszerzenie nie tylko z katalogu. Źródłem `ext install` jest:

| Źródło | Postać | Integralność |
|---|---|---|
| Katalog | `./pack` | Brak: konto ufa katalogowi. |
| Plik archiwum | `./pack-1.2.0.tar.gz`, `.tgz` lub `.tar` | Skrót SHA-256 pliku, gdy podano `--sha256`. |
| Adres | `https://host/path/pack-1.2.0.tar.gz` | `--sha256` jest wymagane. |
| Repozytorium Git | `git+https://host/repo.git#REV` | Commit jest zapisany w pliku blokady; `REV` to gałąź, znacznik lub commit, domyślnie `HEAD`. |
| Rejestr | `NAME` lub `NAME@REQUIREMENT` | Skrót SHA-256 wpisu indeksu oraz podpis wpisu, gdy istnieją zaufane klucze. |

Archiwum zawiera pliki rozszerzenia w swoim korzeniu albo w jednym katalogu.
Rozpakowanie przyjmuje wyłącznie zwykłe pliki i katalogi; wpis ze ścieżką
bezwzględną lub składnikiem `..`, dowiązanie albo plik specjalny jest odrzucany
z `E_UNSUPPORTED`, a archiwum powyżej 256 MiB, 512 MiB po rozpakowaniu lub 10 000
wpisów jest odrzucane z `E_LIMIT`. Rozpakowany katalog jest instalowany tak jak
katalog: manifest jest sprawdzany, kopia powstaje w katalogu tymczasowym i jest
wprowadzana przez zmianę nazwy.

<a id="registry"></a>

### Rejestr

Rejestr jest katalogiem plików statycznych udostępnianych przez HTTPS. Adres
rejestru to `--registry URL` albo zmienna środowiskowa `NURT_EXT_REGISTRY`. Plik
`URL/NAME/index.toml` wymienia wersje rozszerzenia `NAME`:

```toml
format = "nurt-ext-index/1"
name = "acme"

[[version]]
number = "1.2.3"
url = "acme-1.2.3.tar.gz"
sha256 = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08"
signature = "-----BEGIN SSH SIGNATURE-----\n…\n-----END SSH SIGNATURE-----\n"
```

`url` jest adresem albo ścieżką względną do katalogu pliku indeksu; `signature`
jest opcjonalne. `REQUIREMENT` jest wymaganiem Semantic Versioning 2.0.0 (`1.2`,
`^1.2.3`, `>=1.2, <2`, `*`); bez wymagania wybierana jest najwyższa wersja.
Wersja z identyfikatorem wydania wstępnego jest wybierana tylko wtedy, gdy
wymaganie wymienia wydanie wstępne. Wersja w manifeście pobranego archiwum musi
być równa `number`.

<a id="signatures-and-trusted-keys"></a>

### Podpisy i zaufane klucze

Podpisem jest podpis SSH z przestrzenią nazw `nurt-ext` nad bajtami archiwum, w
postaci opakowanej, którą zapisuje `ssh-keygen -Y sign -n nurt-ext FILE`. Plik
`trusted-keys` w katalogu rozszerzeń wymienia klucze publiczne, które mogą
podpisywać rozszerzenia, po jednym kluczu publicznym OpenSSH w wierszu; wiersze
puste lub zaczynające się od `#` są pomijane. `ext trust KEY` dodaje klucz podany
jako tekst albo jako plik, a `ext trust --list` pokazuje klucze z ich odciskami.

Gdy plik wymienia co najmniej jeden klucz, wpis rejestru bez podpisu, podpis
innego klucza albo podpis, który się nie weryfikuje, jest odrzucany z
`E_PERMISSION`. `--signature FILE` sprawdza to samo dla pliku archiwum lub adresu.
Bez zaufanych kluczy podpis nie jest sprawdzany, a wynik instalacji zawiera
`unsigned`.

<a id="lock-file"></a>

### Plik blokady

`ext install SOURCE` zapisuje zainstalowany pakiet w pliku `.nurt.ext.lock`
bieżącego katalogu, a `ext remove` usuwa wpis; `--no-lock` pozostawia plik bez
zmian. Plik jest w formacie TOML:

```toml
format = "nurt-ext-lock/1"

[[package]]
name = "acme"
version = "1.2.3"
source = "registry+https://example.org/ext"
requirement = "^1.2"
url = "https://example.org/ext/acme/acme-1.2.3.tar.gz"
sha256 = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08"
signer = "SHA256:3ZkQpYF9n0u1f9Qm6mT4F5oS0w2s2O9z0b1o3Ew9XzI"
```

`source` jest źródłem w podanej postaci, z adresem rejestru po `registry+`;
`requirement` jest zachowane dla pakietów z rejestru; `url` jest rozwiązanym
adresem archiwum; `sha256` jest skrótem archiwum; `rev` jest commitem źródła Git;
`signer` jest odciskiem klucza, którego podpis został zweryfikowany. Nieznane
klucze są odrzucane.

`ext install` bez źródła instaluje dokładnie pakiety z pliku blokady: każde
archiwum jest pobierane z `url` lub `source` i odrzucane z `E_PERMISSION`, jeśli
jego skrót nie jest równy `sha256` (źródło Git, jeśli jego commit nie jest równy
`rev`). Pakiet, którego zainstalowana wersja jest równa zablokowanej, nie jest
pobierany ponownie. `ext update [NAME]` ponownie rozwiązuje pakiety z rejestru z
pliku blokady w granicach ich `requirement`, instaluje nowsze wersje i zapisuje
plik blokady od nowa. Pakiet zainstalowany z katalogu jest zapisany jako `path:` i
instalowany ponownie tylko wtedy, gdy ten katalog nadal istnieje.

<a id="commands"></a>

### Polecenia

```text
nurt ext install [SOURCE] [--replace] [--sha256 HEX] [--signature FILE] [--registry URL] [--no-lock]
nurt ext update [NAME] [--registry URL]
nurt ext remove NAME [--no-lock]
nurt ext list [--format text|json]
nurt ext trust KEY | FILE | --list
```

Instalacja pakietu z adresu, repozytorium Git lub rejestru uruchamia programy i
czyta sieć, więc nie należy do operacji, które kosz może cofnąć:
zainstalowany katalog usuwa się poleceniem `ext remove`. Samo pobranie jest
poleceniem `http.download` i trafia do kosza.

<a id="trust"></a>

### Zaufanie

Instalacja katalogu nie weryfikuje podpisu ani sumy kontrolnej źródła: konto,
które instaluje rozszerzenie, ufa jego katalogowi źródłowemu. Źródła pakietu są
weryfikowane jak wyżej. Rozszerzenie
WebAssembly działa w piaskownicy środowiska uruchomieniowego WebAssembly i sięga
do plików wyłącznie przez wywołania hosta opisane poniżej, w granicach
`permissions.read` i `permissions.write`; uprawnienia są sprawdzane, gdy
rozszerzenie prosi o ścieżkę, i ponownie, gdy jego zapisy są stosowane. Ta
piaskownica jest właściwością środowiska uruchomieniowego i różni się od warstwy
kopiowania przy zapisie wywołania `run … sandbox: true`. Rozszerzenie natywne działa w procesie silnika bez
takich ograniczeń, dlatego `ext.native` jest domyślnie wyłączone.

<a id="manifest"></a>

## Manifest

```toml
[ext]
name = "acme"
version = "1.2.0"
api = "nurt:ext@1.0"
kind = "wasm"
wasm = "acme.wasm"
description = "Checks of acme files"

[[stage]]
name = "lint"
summary = "Reports problems of acme files."
input = ["entry"]
output = ["finding"]

[[stage.param]]
name = "strict"
type = "bool"
summary = "Reports style problems too."

[[format]]
id = "acme-conf"
extensions = ["acmeconf"]

[[grammar]]
language = "acme"
extensions = ["acme"]
wasm = "grammar/acme.wasm"

[permissions]
read = ["${project}"]
write = []
network = []
```

Nieznane klucze są odrzucane.

<a id="section-ext"></a>

### Sekcja `[ext]`

| Klucz | Typ | Wartość domyślna | Znaczenie |
|---|---|---|---|
| `name` | ciąg znaków | wymagane | Nazwa rozszerzenia i prefiks poleceń: małe litery ASCII, cyfry i `_`, zaczynające się od litery, co najwyżej 64 bajty. Nie może być grupą, poleceniem ani prefiksem polecenia rdzenia. |
| `version` | ciąg znaków | wymagane | Wersja rozszerzenia, Semantic Versioning 2.0.0. |
| `api` | ciąg znaków | wymagane | Wymagana wersja interfejsu, `nurt:ext@MAJOR.MINOR`; numer poprawki jest akceptowany i ignorowany. |
| `kind` | `"wasm"` \| `"native"` | wymagane | Postać dystrybucji. |
| `wasm` | ciąg znaków | brak | Plik komponentu; wymagany dla `kind = "wasm"`. |
| `library` | ciąg znaków | brak | Plik biblioteki; wymagany dla `kind = "native"`. |
| `description` | ciąg znaków | brak | Opis w jednym wierszu; streszczenie grupy poleceń. |

Nazwy plików są ścieżkami względnymi wewnątrz katalogu rozszerzenia; `..`,
ścieżki bezwzględne i prefiksy korzenia są odrzucane.

<a id="entries-stage"></a>

### Wpisy `[[stage]]`

Każdy wpis deklaruje polecenie `<ext.name>.<name>`.

| Klucz | Typ | Wartość domyślna | Znaczenie |
|---|---|---|---|
| `name` | ciąg znaków | wymagane | Nazwa polecenia bez prefiksu; te same reguły co `ext.name`. |
| `summary` | ciąg znaków | generowane | Opis w jednym wierszu. |
| `input` | tablica ciągów znaków | `[]` | Przyjmowane rodzaje rekordów; `any` przyjmuje każdy rodzaj. |
| `output` | tablica ciągów znaków | `[]` (dowolny rodzaj) | Wytwarzane rodzaje rekordów. |
| `source` | wartość logiczna | `false` | Polecenie może rozpocząć potok. Polecenie z pustym `input` musi być źródłem. |
| `writes` | wartość logiczna | `false` | Polecenie zmienia pliki; wymaga niepustego `permissions.write`. |
| `network` | wartość logiczna | `false` | Polecenie łączy się z siecią; wymaga niepustego `permissions.network`. |
| `param` | tablica tabel | `[]` | Parametry, z kluczami parametru katalogu poleceń. |

Polecenie bez `writes` jest etapem odczytu kategorii `transform` (lub `source`
bez wejścia). Polecenie z `writes` jest etapem zmiany z odwracalnym skutkiem
lokalnym.

<a id="entries-format"></a>

### Wpisy `[[format]]`

| Klucz | Typ | Wartość domyślna | Znaczenie |
|---|---|---|---|
| `id` | ciąg znaków | wymagane | Identyfikator formatu: małe litery ASCII, cyfry, `_` i `-`. |
| `extensions` | tablica ciągów znaków | `[]` | Rozszerzenia nazw plików bez początkowej kropki. |
| `editable` | wartość logiczna | `false` | Klucze można zmieniać z zachowaniem układu. |

<a id="entries-grammar"></a>

### Wpisy `[[grammar]]`

| Klucz | Typ | Wartość domyślna | Znaczenie |
|---|---|---|---|
| `language` | ciąg znaków | wymagane | Identyfikator języka; te same reguły co `format.id`. |
| `extensions` | tablica ciągów znaków | `[]` | Rozszerzenia nazw plików bez początkowej kropki. |
| `wasm` | ciąg znaków | wymagane | Plik komponentu gramatyki. |
| `tags` | ciąg znaków | brak | Plik zapytań o znaczniki. |
| `locals` | ciąg znaków | brak | Plik zapytań o zakresy lokalne. |

<a id="section-permissions"></a>

### Sekcja `[permissions]`

| Klucz | Typ | Wartość domyślna | Znaczenie |
|---|---|---|---|
| `read` | tablica ciągów znaków | `[]` | Katalogi, które rozszerzenie może odczytywać. |
| `write` | tablica ciągów znaków | `[]` | Katalogi, które rozszerzenie może zmieniać; są także odczytywalne. |
| `network` | tablica ciągów znaków | `[]` | Hosty, z którymi rozszerzenie może się łączyć. |

Katalog jest bezwzględny albo zaczyna się od symbolu zastępczego:

| Symbol zastępczy | Wartość podczas wykonania |
|---|---|
| `${project}` | Katalog bazowy żądania. |
| `${home}` | Katalog domowy konta. |
| `${temp}` | Katalog tymczasowy. |
| `${ext}` | Katalog rozszerzenia. |

Wpis, którego symbol zastępczy nie ma wartości, niczego nie przyznaje. Ścieżka
jest przyznana, gdy leży poniżej przyznanego katalogu zarówno w postaci
zapisanej, jak i po rozwiązaniu dowiązań symbolicznych. Ścieżki ze składnikami
`..` i ścieżki względne są odrzucane.

<a id="interface-versions"></a>

## Wersje interfejsu

Host implementuje `nurt:ext@1.0`. Manifest jest akceptowany, gdy jego wersja
główna jest równa wersji głównej hosta, a jego wersja podrzędna nie jest nowsza.
Każda inna wersja powoduje niepowodzenie instalacji z błędem `E_CATALOG`, a
komunikat wymienia obie wersje.

<a id="webassembly-interface"></a>

## Interfejs WebAssembly

Komponent implementuje świat `extension` pakietu `nurt:ext@1.0.0`:

```wit
package nurt:ext@1.0.0;

interface host {
    record failure {
        code: string,
        message: string,
    }

    enum log-level {
        error,
        warn,
        info,
        debug,
        trace,
    }

    read-file: func(path: string) -> result<list<u8>, failure>;
    list-dir: func(path: string) -> result<list<string>, failure>;
    write-file: func(path: string, content: list<u8>) -> result<_, failure>;
    log: func(level: log-level, message: string);
}

interface stage {
    run: func(command: string, args: string, input: list<string>) -> result<list<string>, string>;
}

world extension {
    import host;
    export stage;
}
```

<a id="function-stagerun"></a>

### Funkcja `stage.run`

| Parametr | Typ | Wartość |
|---|---|---|
| `command` | ciąg znaków | Pełna nazwa polecenia, `<extension>.<name>`. |
| `args` | ciąg znaków | Obiekt JSON z nazwy parametru na wartość; parametry bez wartości są pomijane. Wyrażenia dla poszczególnych rekordów są obliczane jednokrotnie, bez rekordu. |
| `input` | lista ciągów znaków | Rekordy wejściowe, po jednym dokumencie JSON każdy. |

Wynik: rekordy wyjściowe, po jednym dokumencie JSON każdy, albo komunikat
opisujący, dlaczego polecenie zakończyło się niepowodzeniem.

Rekord ma postać JSON `{"kind": "<record kind>", "fields": {...}}` z wartościami
pól w zwykłym JSON (teksty, liczby, wartości logiczne, listy i obiekty).
Składniki inne niż `kind` i `fields` są odrzucane.

<a id="host-calls"></a>

### Wywołania hosta

| Wywołanie | Dostęp | Wynik |
|---|---|---|
| `read-file` | poniżej `permissions.read` lub `permissions.write` | Cała zawartość pliku, co najwyżej `limits.max_file_bytes_text` bajtów. |
| `list-dir` | poniżej `permissions.read` lub `permissions.write` | Nazwy wpisów w kolejności bajtów. |
| `write-file` | poniżej `permissions.write`, polecenia z `writes = true` | Zapis jest rejestrowany, a nie wykonywany. Podgląd pokazuje go jako zmianę; krok zastosowania zapisuje go przez kosz, więc zmianę można cofnąć. Zarejestrowane zapisy jednego wywołania mają razem co najwyżej `limits.max_file_bytes_text` bajtów; kolejny zapis jest odrzucany z błędem `E_LIMIT`. |
| `log` | zawsze | Dodaje zdarzenie `log` z poleceniem jako źródłem. |

Odrzucone wywołanie zwraca `failure` z kodem `E_PERMISSION`, `E_PATH_RELATIVE`,
`E_NOT_FOUND`, `E_LIMIT` lub `E_IO`. Gdy polecenie kończy się wtedy
niepowodzeniem, błędem polecenia jest odrzucone wywołanie.

<a id="limits"></a>

### Limity

| Limit | Wartość | Błąd |
|---|---|---|
| Paliwo wykonania na wywołanie | 10 000 000 000 jednostek, około jednej na instrukcję | `E_LIMIT` |
| Pamięć liniowa na instancję | 512 MiB | `E_STAGE_FAILED` |

Każde wywołanie działa w nowej instancji; żaden stan nie przetrwa między
wywołaniami.

<a id="native-libraries"></a>

## Biblioteki natywne

Rozszerzenie natywne to biblioteka współdzielona eksportująca trzy funkcje C:

```c
uint32_t nurt_ext_api(void);
int32_t nurt_ext_run(const uint8_t *request, size_t request_len,
                     uint8_t **response, size_t *response_len);
void nurt_ext_free(uint8_t *response, size_t response_len);
```

| Funkcja | Kontrakt |
|---|---|
| `nurt_ext_api` | Zwraca wersję interfejsu jako `MAJOR << 16 \| MINOR`. |
| `nurt_ext_run` | Otrzymuje obiekt JSON `{"command", "args", "input"}` i zapisuje odpowiedź zaalokowaną przez bibliotekę. Status 0 z `{"records": [...]}`; każdy inny status z `{"error": "<message>"}`. |
| `nurt_ext_free` | Zwalnia odpowiedź; wywoływana dokładnie raz na odpowiedź. |

Kod natywny działa z uprawnieniami procesu, więc host nie może ograniczyć
ścieżek, do których sięga. Rozszerzenia natywne są ładowane wyłącznie przy
`ext.native = true` i nie mogą deklarować poleceń z `writes = true`.

<a id="native-function-calls"></a>

## Wywołania funkcji natywnych

Rozszerzenie natywne może wiązać polecenia z funkcjami biblioteki bez funkcji
punktu wejścia opisanego wyżej. Manifest wskazuje bibliotekę, symbol i sygnaturę C
każdego polecenia. Forma wymaga kompilacji z funkcją `native` i `ext.native = true`;
jej powody i ograniczenia opisuje [Bezpieczeństwo](../site/security.md).

```toml
[ext]
name = "mathlib"
version = "1.0.0"
api = "nurt:ext@1.0"
kind = "native"
system_library = "libm.so.6"
description = "Functions of the C mathematical library"

[[stage]]
name = "hypot"
summary = "Length of the hypotenuse of a right triangle."
source = true

[[stage.param]]
name = "x"
type = "number"
required = true
position = 1

[[stage.param]]
name = "y"
type = "number"
required = true
position = 2

[stage.call]
symbol = "hypot"
args = ["f64", "f64"]
returns = "f64"
```

| Klucz | Typ | Znaczenie |
|---|---|---|
| `ext.library` | tekst | Plik biblioteki wewnątrz katalogu rozszerzenia. |
| `ext.system_library` | tekst | Nazwa pliku, którą rozwiązuje ładowarka systemu, taka jak `libm.so.6`, `libm.dylib` lub `ucrtbase.dll`: litery, cyfry i `.`, `_`, `-`, `+`, bez ścieżki. Podaje się dokładnie jedno z `library` i `system_library`. |
| `stage.call.symbol` | tekst | Nazwa funkcji: identyfikator C o długości najwyżej 128 znaków. |
| `stage.call.args` | tablica tekstów | Typ C każdego parametru, w kolejności wpisów `[[stage.param]]`. |
| `stage.call.returns` | tekst | Typ C wyniku, domyślnie `void`. |

Typy `args`: `i32`, `i64`, `u32`, `u64` (parametr jest liczbą całkowitą z zakresu
typu), `bool`, `f64` (liczba), `text` (tekst przekazywany jako `const char *`
zakończony NUL; tekst zawierający NUL jest odrzucany) oraz `buffer` (tekst
przekazywany jako dwa argumenty: wskaźnik do jego bajtów i ich liczba jako
`size_t`). Typy `returns`: `void`, `i32`, `i64`, `u32`, `u64`, `bool`, `f64` oraz
`text`, czyli `const char *` należący do biblioteki i ważny do następnego
wywołania, który jest kopiowany i nigdy nie jest zwalniany.

Sygnatura należy do jednej z dwóch klas. Wszystkie parametry są liczbami
całkowitymi, `bool`, `text` lub `buffer`, w sumie najwyżej 6 słów maszynowych
(`buffer` to dwa), a wynik jest dowolnego typu; albo wszystkie parametry są `f64`,
najwyżej 4, a wynik jest `f64`. Każda inna sygnatura jest odrzucana przy
odczycie manifestu z `E_CATALOG`. Polecenie z `stage.call` jest źródłem
(`source = true`), nie ma rodzajów wejścia i nie może deklarować `writes` ani
`network`; rozszerzenie z jednym takim poleceniem ma wyłącznie takie polecenia.

Polecenie zwraca jeden rekord rodzaju `map` z elementem `value`: wynikiem albo
`null` dla `void`. Wywołanie jest skutkiem zewnętrznym, którego nie można cofnąć:
polecenie należy do kategorii `change` ze skutkiem `external` i odwracalnością
`irreversible`, plan programu nie wywołuje funkcji, a raport wymienia wywołanie
wśród skutków nieodwracalnych ze rodzajem `external_effect`. Wywołanie działa w
procesie silnika i w wątku, który wykonuje program; funkcja, która nie ma
zadeklarowanej sygnatury, albo funkcja, która ulega awarii, kończy proces.

Błędy: `E_CATALOG` dla odrzuconej sygnatury, `E_UNSUPPORTED`, gdy kompilacja nie
ma rozszerzeń natywnych albo `ext.native` jest wyłączone, `E_TYPE` dla argumentu,
który nie jest zadeklarowanego typu, `E_INVALID_VALUE` dla liczby całkowitej poza
zakresem jej typu albo tekstu z NUL, `E_NOT_FOUND`, gdy nie można znaleźć
biblioteki lub symbolu.

<a id="errors"></a>

## Błędy

| Kod | Warunek |
|---|---|
| `E_CATALOG` | Odrzucony manifest, niezgodność wersji interfejsu, nazwa rdzenia, komponent lub biblioteka nie do użycia, brakujący eksport `nurt:ext/stage@1.0.0`, nazwa zajęta w rejestrze. |
| `E_PERMISSION` | Wywołanie hosta dotarło do ścieżki poza uprawnieniami. |
| `E_STAGE_FAILED` | Polecenie zwróciło niepowodzenie, zakończyło się pułapką, zwróciło nieprawidłowy rekord albo zaplanowało zapisy bez `writes = true`. |
| `E_LIMIT` | Polecenie wyczerpało swoje paliwo wykonania. |
| `E_UNSUPPORTED` | Rozszerzenie natywne niedozwolone lub niewbudowane albo polecenie natywne deklaruje `writes = true`. |
| `E_NOT_FOUND`, `E_EXISTS`, `E_IO` | Instalacja, usuwanie i listowanie. |

<a id="examples"></a>

## Przykłady

Polecenie odczytu rozszerzenia w potoku:

```
find src -name '*.acme' |> acme.lint strict=true
```

Manifest polecenia, które zmienia pliki:

```toml
[ext]
name = "fmt"
version = "0.3.0"
api = "nurt:ext@1.0"
kind = "wasm"
wasm = "fmt.wasm"

[[stage]]
name = "apply"
input = ["entry"]
writes = true

[permissions]
write = ["${project}"]
```

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
