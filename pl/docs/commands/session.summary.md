---
command: session.summary
group: session
summary: Podsumowuje zmiany sesji jako markdown dla człowieka: pliki według katalogów, dodane i usunięte wiersze, zmienione symbole oraz przyczyny, które podaje sesja.
since: 0.1.5
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/session.summary.md -->
<!-- Responsibility:   Documents session.summary.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# session.summary

<a id="synopsis"></a>

## Składnia

```text
session.summary [name: value]...
```

<a id="description"></a>

## Opis

`session.summary` składa, według stałych reguł, krótki tekst markdown o tym, co
zmieniła sesja. Tekst jest gotowy do wklejenia do raportu. Powstaje z danych
`session.changes` i z niczego innego: część, dla której kosz nie ma danych,
jest pomijana, a żadna przyczyna nie jest nigdy zgadywana.

Tekst ma te części:

| Część | Zawartość |
|---|---|
| przegląd | liczba plików, ile z nich utworzono, zmieniono, usunięto i przeniesiono, dodane i usunięte wiersze oraz liczba operacji |
| katalogi | jeden nagłówek dla każdego katalogu, w kolejności ścieżek, z plikami pod nim; nagłówek jest względny wobec `base`, gdy wywołanie go podaje (`.` to sam `base`), a w przeciwnym razie bezwzględny, a postać strukturalna zawsze nazywa katalog bezwzględny |
| wiersz pliku | nazwa pliku, co się z nim stało, dodane i usunięte wiersze, liczba operacji oraz uwaga, gdy zawartość jest binarna, plik jest katalogiem albo plik zmieniono poza koszem po sesji |
| symbole | dla pliku w języku, który ma wbudowaną gramatykę (zob. `code.languages`), symbole, które dodano, usunięto lub zmieniono między zawartością sprzed pierwszej operacji a zawartością teraz; symbol jest taki sam, gdy jego definicja jest tym samym tekstem |
| zadanie | nazwa najnowszego znacznika (`session.mark`) ustawionego przed pierwszą operacją, która dotknęła pliku |
| label, description | `label` i `description` operacji, które dotknęły pliku (`run`) |
| rewizje | komunikaty rewizji, które sesja zapisała (`git.commit`), tylko pierwszy wiersz, z numerem operacji |

`why` zmiany jest tylko tym, co mówią te dane: nazwa zadania, etykieta lub opis
podane przez program oraz komunikat rewizji. Plik, którego żadne z nich nie dotyczy,
nie ma takiego wiersza. Komunikaty rewizji są wymieniane osobno, ponieważ rewizja
nie nazywa w koszu plików, które zawiera.

`format: json` daje te same dane jako strukturę: jeden rekord `group` dla każdego
katalogu, którego `key` jest katalogiem, `count` liczbą plików, a `items` plikami z
`path`, `action`, `from`, `operations`, `added`, `removed`, `binary`,
`changed_outside_nurt`, `symbols` (listy `added`, `removed` i `changed`, każdy wpis z
`name` i `kind`), `task` i `reasons` (każda z `op`, `kind` i `text`); pole bez danych
jest nieobecne. Rewizje są w `items` rekordu nagłówka, którego `key` to `commits`.

`since`, `path`, `glob` i `agent` wybierają operacje i pliki tak jak w
`session.changes`: `since` przyjmuje numer operacji, nazwę znacznika lub czas (`ago(10m)`), plik, który
zmieniły wygasłe operacje, nie występuje, co tekst stwierdza, a wywołanie bez sesji i
bez `agent` kończy się błędem `E_MISSING_PARAM`. Plik większy niż 4 MiB, zawartość
binarna i zawartość, której kosz nie zachował, nie mają liczników wierszy ani
symboli. Wynik zależy wyłącznie od kosza i plików, więc dwa wywołania bez zmiany
między nimi dają ten sam tekst.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `since` | `int \| instant \| text` | pierwsza operacja sesji | Tylko operacje po tym numerze operacji, po tym znaczniku sesji albo zatwierdzone po tym czasie (`ago(10m)` lub czas bezwzględny). |
| `path` | `path` | brak | Tylko ten plik albo pliki pod tym katalogiem. |
| `glob` | `glob` | brak | Tylko pliki, których ścieżka pasuje do wzorca; wzorzec bez separatora pasuje do nazw plików na dowolnej głębokości. |
| `agent` | `text` | bieżąca sesja | Podsumowuje zmiany zapisane przez tę sesję; sesja identyfikuje agenta. |
| `format` | `enum(markdown\|json)` | `markdown` | Postać wyniku: jeden tekst markdown albo jeden rekord group na katalog z tymi samymi danymi. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Postać | Wejście | Wyjście |
|---|---|---|
| domyślna | `none` | `text`, `group` |

<a id="effect"></a>

## Skutek

| Właściwość | Wartość |
|---|---|
| Kategoria | `log` |
| Skutek | `read` |
| Odwracalność | `read` |
| Implementacja | `builtin` |

<a id="examples"></a>

## Przykłady

Podsumowanie bieżącej sesji:

```nurt example
session.summary
```

Podsumowanie zadania, które rozpoczęło się od znacznika:

```nurt example
session.summary since: "refactor-config"
```

Podsumowanie jednego katalogu i dane jako struktura:

```nurt example
session.summary path: "/home/user/app/src" format: json
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_MISSING_PARAM` | wywołanie nie ma sesji ani `agent` | ustaw opcję żądania `session` albo podaj `agent` |
| `E_INVALID_VALUE` | wzorzec jest nieprawidłowy albo `since` lub `format` ma nieprawidłową wartość | podaj prawidłowy wzorzec i prawidłowe wartości `since` i `format` |
| `E_NOT_FOUND` | sesja nie ma znacznika o tej nazwie | wymień znaczniki za pomocą `session.mark` |
| `E_IO` | pliku albo zawartości przechowywanej przez kosz nie można odczytać | sprawdź plik i `log.status` |

<a id="related"></a>

## Powiązane

`session.changes`, `session.mark`, `history`, `undo`, `code.symbols`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
