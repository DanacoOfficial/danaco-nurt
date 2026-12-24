---
command: verify
group: core
summary: Sprawdza zmianę potokiem i wycofuje zmianę, gdy sprawdzenie zawodzi.
since: 0.1.0
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/verify.md -->
<!-- Responsibility:   Documents verify.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# verify

<a id="synopsis"></a>

## Składnia

```text
effect |> verify [<check>] [name: value]...
```

<a id="description"></a>

## Opis

`verify` uruchamia sprawdzenie po zmianie i zachowuje zmianę tylko wtedy, gdy
sprawdzenie przechodzi. Występuje w dwóch miejscach: na końcu jednego potoku,
gdzie sprawdza ten potok, oraz jako ostatnia instrukcja bloku `steps` albo
skryptu, gdzie sprawdza wszystkie kroki bloku jako jedną transakcję.

### Jeden potok

`effect |> verify (<check>)` uruchamia potok `check` po skutku programu, z
rekordami `effect` jako jego wejściem, i odczytuje całe jego wyjście. Gdy
sprawdzenie się powiedzie, rekordy `effect` przechodzą dalej bez zmian. Gdy
którykolwiek etap sprawdzenia zawiedzie, na przykład `assert` wewnątrz niego,
zmiana jest wycofywana z kosza, a program kończy się błędem
`E_ROLLED_BACK`, który zawiera błąd sprawdzenia; gdy wycofanie nie może
przywrócić każdego pliku, błędem jest `E_ROLLBACK_FAILED` z listą plików, których
dotyczy.

Program uruchomiony przez sprawdzenie, który nie kończy się powodzeniem, sam powoduje niepowodzenie sprawdzenia: kod zakończenia inny niż 0, zakończenie sygnałem, limit czasu, bezczynność albo zadanie, które się nie skończyło. `... |> verify (run ["pytest"])` oznacza to samo co `... |> verify (run ["pytest"] |> assert exit_code: 0)`, a błędem jest `E_ASSERT` pierwszego takiego programu, z jego poleceniem, kodem zakończenia i końcem wyjścia. Sprawdzenie z własnym `assert` jest oceniane przez ten `assert`: `run [...] |> assert exit_code: 1` oczekuje niepowodzenia programu.

Błąd sprawdzenia jest przekazywany w `cause` w całości, bez skracania.
Sprawdzenie, które uruchamia program i sprawdza jego kod zakończenia
(`run … |> assert exit_code: 0`), podaje więc przyczynę niepowodzenia bez drugiego
wywołania: `cause` jest błędem `E_ASSERT` z `details.exec` (polecenie, kod
zakończenia, błędy znanego narzędzia, takiego jak `cargo`, z `file:line:col`,
ostatnie wiersze wyjścia i plik z całym wyjściem). Tekst błędu zapisuje przyczynę
pod wierszem `E_ROLLED_BACK`, na przykład:

```text
ERROR verify · E_ROLLED_BACK · the verification failed and the effect was rolled back
  cause E_ASSERT  stage 5a  expected exit code 0, found 101
    exec cargo: 3 errors, 1 warning
    exec error src/a.rs:12:5  E0308  mismatched types
    exec full /spool/j7-stderr.txt
```

Sprawdzenie zwykle uruchamia budowanie lub test (`run … |> assert exit_code: 0`)
albo ponownie odczytuje zmienione pliki. Jest wykonywane na etapie `6`, po
etapach, które odczytują rekordy skutku.

### Kilka kroków w jednej transakcji

`verify`, które jest ostatnią instrukcją bloku `steps`, sprawdza wynik każdego
poprzedzającego go kroku. Blok jest jednym wpisem kosza, tak jak bez
`verify`: kroki zmieniają dowolną liczbę plików dowolnymi poleceniami
zmieniającymi (`edit`, `write`, `replace`, `insert`, `rename`, `remove`, `move`,
`copy`, `code.rename` i innymi) i razem się utrzymują albo razem upadają.

```text
steps {
    <step>
    <step>
    verify [<check>] [allow_incomplete: true]
}
```

Skrypt, czyli program złożony z kilku instrukcji, który kończy się instrukcją
`verify`, jest tym samym blokiem: instrukcje po początkowych instrukcjach `params`
i `define` są jego krokami, więc skrypt z kilku potoków nie potrzebuje ani
`steps`, ani `script: true`. `verify` kończy wyłącznie blok lub skrypt na
najwyższym poziomie programu; w bloku wewnątrz innej konstrukcji i w bloku, który
nie ma przed sobą żadnego kroku, jest błędem (`E_ARG`).

Cały blok kończy się na jeden z trzech sposobów.

| Wynik | Pliki | Rezultat |
|---|---|---|
| Sprawdzenie przechodzi | wszystkie kroki są zachowane | jeden rekord z liczbą kroków, plików i zmian, skrótem sprawdzenia i `op`, numerem jedynego wpisu kosza; `undo <op>` cofa każdy plik bloku |
| Krok zawodzi | wykonane już kroki są wycofywane, reszta nie jest uruchamiana | `E_ROLLED_BACK`, którego `cause` jest błędem kroku, z `details.step` (numer kroku) i `details.command` |
| Sprawdzenie zawodzi | każdy krok jest wycofywany | `E_ROLLED_BACK`, którego `cause` jest błędem sprawdzenia, z `details.diff` |

`details.diff` wycofania po nieudanym sprawdzeniu zawiera `text`, czyli różnicę
wycofanych zmian jako tekst unified, obcięty na końcu wiersza w granicach
`budget_chars` (najwyżej 3000 znaków), `files`, liczbę plików, których dotyczy, oraz
`file`, plik w katalogu stanu, który zawiera całą różnicę, gdy tekst został
obcięty. Agent odczytuje z niej, czym była zmiana, i nie odtwarza jej.
`details.restored` wymienia pliki, które wycofanie przywróciło.

Podgląd bloku planuje każdy krok, niczego nie zapisuje, nie uruchamia sprawdzenia i
zwraca jeden rekord, który nazywa sprawdzenie, jakie zostałoby uruchomione.

### Sprawdzenie

`check` jest programem w nawiasach, jak w postaci dla jednego potoku. Gdy go nie
podano, sprawdzeniem jest `project.check` dla katalogu każdego projektu, który
zawiera zmieniony plik, z `wait: forever`, ponieważ wynik zadania w tle nie ma
pola `passed`. Projektem pliku jest najbliższy katalog nad nim, który ma plik
projektu: `Cargo.toml`, `go.mod`, `package.json`, `tsconfig.json`, `pyproject.toml`
lub `pytest.ini`. Sprawdzenie domyślne wykonuje kroki `build`, `lint` i `test`;
`format` jest pomijane, ponieważ formater przepisałby pliki po zatwierdzeniu wpisu,
a `undo` wpisu natrafiłoby na pliki, które od tego czasu się zmieniły.

Werdykt sprawdzenia domyślnego ma stany `project.check`:

| Stan | Znaczenie | Rezultat |
|---|---|---|
| `passed` | każdy krok został wykonany i żaden nie zawiódł | zmiana pozostaje |
| `failed` | krok zawiódł albo zakończył się błędem | zmiana jest wycofywana; przyczyna wymienia nieudany krok, jego pierwsze diagnostyki jako `file:line:column  code  message`, nieudane testy, plik z całym wyjściem i program, który uruchamia krok ponownie |
| `incomplete` | żaden krok nie zawiódł, ale któryś krok nie został wykonany: brakuje narzędzia, projekt nie ma frameworka testowego albo testy nie znalazły żadnych testów | zmiana jest wycofywana; przyczyna wymienia każdy krok z powodem i mówi, co zrobić |

Sprawdzenie `incomplete` nie jest zaliczeniem. Krok, którego projekt nie ma
(projekt `node` bez skryptu `build`, krok, którego nie planuje żadna reguła), nie
jest liczony jako brakujący. `allow_incomplete: true` przyjmuje niepełne
sprawdzenie i zachowuje zmianę; nieudane sprawdzenie nigdy nie jest przyjmowane.

Gdy żaden projekt nie zawiera zmienionego pliku, `verify` bez `check` kończy się
błędem `E_MISSING_PARAM`, zanim cokolwiek zostanie zmienione, a błąd niesie program
z sprawdzeniem do zapisania. Kroki są planowane, zanim zostaną zastosowane, aby
znaleźć pliki; gdy planowanie się nie powiedzie, ponieważ krok potrzebuje skutku
wcześniejszego, sprawdzenie jest wybierane dopiero na końcu uruchomienia.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `check` | `pipeline` | brak | Potok, który sprawdza wynik zmiany; `project.check` projektu zmienionych plików, gdy pominięty. |
| `allow_incomplete` | `bool` | `false` | Zachowuje zmianę, gdy sprawdzenie domyślne nie wykonało każdego kroku. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Forma | Wejście | Wyjście |
|---|---|---|
| default | `effect` | `effect` |

<a id="effect"></a>

## Skutek

| Właściwość | Wartość |
|---|---|
| Kategoria | `check` |
| Skutek | `read` |
| Odwracalność | `reversible` |
| Implementacja | `builtin` |
| Warunki odwracalności | Nieudane sprawdzenie wycofuje poprzedzającą zmianę z kosza. |

<a id="examples"></a>

## Przykłady

Zastąpienie wywołania i zachowanie zmiany tylko wtedy, gdy projekt nadal się buduje:

```nurt example
search /oldName\(/ "/home/user/project/src" |> replace "newName(" |> verify (run ["go", "build", "./..."] cwd: "/home/user/project" |> assert exit_code: 0)
```

Wycofanie zapisu, gdy plik nie zawiera już wymaganego klucza:

```nurt example
write "/home/user/project/config.toml" text: "name = 1" mode: overwrite |> verify (lines "/home/user/project/config.toml" |> assert contains: "version")
```

Zachowanie zmiany wersji tylko wtedy, gdy testy przechodzą:

```nurt example
write "/home/user/project/VERSION" text: "1.4.0" mode: overwrite |> verify (run ["make", "test"] cwd: "/home/user/project" |> assert exit_code: 0)
```

Zmiana dwóch plików źródłowych i wersji w jednej transakcji oraz zachowanie
wszystkich trzech tylko wtedy, gdy przechodzi kontrola projektu, do którego
należą. Jedno `undo` z numerem wpisu cofa trzy pliki:

```nurt example
steps {
    replace /oldName\(/ "newName(" in: ["/home/user/app/src/main.go", "/home/user/app/src/util.go"]
    write "/home/user/app/VERSION" text: "1.4.0" mode: overwrite
    verify
}
```

Sprawdzenie bloku własnym programem:

```nurt example
steps {
    write "/home/user/app/a.txt" text: "alpha" mode: overwrite
    write "/home/user/app/b.txt" text: "beta" mode: overwrite
    verify (run ["make", "test"] cwd: "/home/user/app" |> assert exit_code: 0)
}
```

Zakończenie skryptu instrukcją `verify` i przyjęcie sprawdzenia, które nie mogło
wykonać każdego kroku:

```nurt example
write "/home/user/app/a.txt" text: "alpha" mode: overwrite
write "/home/user/app/b.txt" text: "beta" mode: overwrite
verify allow_incomplete: true
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_ROLLED_BACK` | sprawdzenie zawiodło albo zawiódł krok bloku, a zmiana została wycofana; przyczyna zawiera cały błąd sprawdzenia lub kroku, dla nieudanego uruchomienia z `details.exec`, dla bloku z `details.diff` i `details.step` | popraw zmianę lub sprawdzenie (wymienione błędy, różnicę) i uruchom program ponownie |
| `E_ROLLBACK_FAILED` | wycofanie nie mogło przywrócić każdego pliku; pliki są wymienione | przywróć wymienione pliki za pomocą `undo` lub ręcznie |
| `E_MISSING_PARAM` | nie podano `check` i żaden projekt nie obejmuje zmienionych plików; nic nie zmieniono | zapisz sprawdzenie w nawiasach po `verify`, na przykład `project.check "<directory>" wait: forever` z `assert all: passed` |
| `E_ARG` | `verify` kończy blok bez kroku albo blok wewnątrz innej konstrukcji | umieść `verify` na końcu bloku `steps` albo skryptu na najwyższym poziomie programu |
| `E_TYPE` | `check` nie jest potokiem | ujmij potok sprawdzenia w nawiasy |

<a id="related"></a>

## Powiązane

`assert`, `project.check`, `undo`, `history`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
