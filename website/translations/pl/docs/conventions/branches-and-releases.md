<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/conventions/branches-and-releases.md -->
<!-- Responsibility:   Documents the branches, the order of a release and the state of main. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.12, 2026-12-05 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# Gałęzie i wydania {#branches-and-releases}

## Stan `main` {#the-state-of-main}

`main` jest bieżącym wydaniem. Zawartość `main` jest równa zawartości najnowszego
podpisanego znacznika wydania `vX.Y.Z` w każdej chwili między dwoma wydaniami:

```sh
git diff --quiet "$(git describe --tags --abbrev=0 --match 'v*' origin/main)" origin/main
```

Polecenie kończy się kodem 0. Żadna rewizja nie trafia do `main` między dwoma
wydaniami: poprawka, funkcja, zmiana dokumentacji i aktualizacja zależności
czekają na swoich gałęziach do wydania, które je zawiera.

## Gałęzie {#branches}

| Gałąź | Zawartość | Baza | Scalana do |
|---|---|---|---|
| `main` | bieżące wydanie | — | — |
| `release-X.Y.Z` | następne wydanie: scalona dla niego praca i rewizja wydania | `main` | `main`, gdy wydanie jest publikowane |
| `fix/<topic>`, `feat/<topic>`, `docs/<topic>`, `build/<topic>` | jedna zmiana | znacznik bieżącego wydania albo `release-X.Y.Z`, gdy istnieje | `release-X.Y.Z` |

Gałąź robocza zawiera jedną zmianę, tak jak pull request zawiera jedną zmianę
([CONTRIBUTING.md](../../CONTRIBUTING.md)). Jej rewizje są zgodne z
[konwencjami rewizji](commits.md) i są podpisane. Nazwa tematu jest zgodna z
[regułami nazewnictwa](naming.md).

Repozytorium ma w każdej chwili wyłącznie te gałęzie:

- `main`;
- dokładnie jedną otwartą gałąź `release-X.Y.Z` następnego wydania;
- krótkotrwałe gałęzie robocze, z których każda jest czołem otwartego pull
  requestu do `release-X.Y.Z`. Gałąź robocza jest usuwana, gdy jej pull request
  zostaje scalony (ustawienie repozytorium usuwa gałąź czoła po scaleniu) albo
  zamknięty.

Gałąź, która nie jest czołem takiego pull requestu, druga gałąź wydania i gałąź
o nazwie `release/<nazwa>` nie są utrzymywane: ich zmiana jest scalana przez
pull request do `release-X.Y.Z` albo gałąź jest usuwana. Pull request, którego
bazą jest `main`, a czołem nie jest `release-X.Y.Z` (na przykład aktualizacja
zaproponowana przez Dependabot), jest przekierowywany do `release-X.Y.Z`.

Workflow [Branch policy](../../.github/workflows/branch-policy.yml) i skrypt
[tools/ci/check-branches.sh](../../tools/ci/check-branches.sh) wymuszają te
zasady: przy każdym pull requeście (otwarcie, edycja, aktualizacja) workflow
przekierowuje pull request do `main` na otwartą gałąź wydania, a następnie
kończy się błędem, gdy zasada jest złamana; przebieg codzienny i ręczny
sprawdzają gałęzie repozytorium. `Branch policy` jest wymaganą kontrolą gałęzi
chronionych.

## Gałęzie chronione i niechronione {#protected-and-unprotected-branches}

Zestaw reguł organizacji DanacoOfficial chroni gałąź domyślną i każdą gałąź
`release-*` (oraz `release/*`) w każdym repozytorium organizacji: zmiana trafia
tylko przez pull request, bez wymaganych zatwierdzeń. Zestaw reguł `Ochrona main`
tego repozytorium dotyczy tych samych gałęzi i dodaje wymagane kontrole. Na
chronionej gałęzi tego repozytorium:

- zmiana trafia tylko przez pull request; bezpośredni push jest odrzucany;
- pull request jest scalany dopiero po przejściu wymaganych kontroli ciągłej
  integracji (Format, Clippy i Test w systemach Linux, macOS i Windows,
  Documentation, Dependency policy, Repository content, Shell scripts,
  Workflow files, Commit messages and sign-off) i tylko wtedy, gdy gałąź jest
  aktualna względem swojej bazy.

Zestaw reguł nie blokuje usunięcia chronionej gałęzi, przepisania jej historii
ani scalenia z nierozwiązanymi wątkami przeglądu. Utworzenie chronionej gałęzi
(nowej `release-X.Y.Z` z `main`) nie czeka na wymagane kontrole.

Gałąź robocza jest niechroniona: push, przepisanie historii i usunięcie są na
niej dozwolone bez kontroli, dopóki jej pull request do `release-X.Y.Z` jest
otwarty.

## Kolejność wydania {#order-of-a-release}

1. Gałąź `release-X.Y.Z` jest tworzona z `main`. `X.Y.Z` jest zgodne z
   [Semantic Versioning 2.0.0](https://semver.org/spec/v2.0.0.html) względem
   bieżącego wydania.
2. Gałęzie robocze są scalane do `release-X.Y.Z` przez pull requesty. Każdy pull
   request przechodzi kontrole z
   [CONTRIBUTING.md](../../CONTRIBUTING.md#checks-before-a-pull-request) oraz
   ciągłą integrację w systemach Linux, macOS i Windows.
3. Gdy praca jest ukończona, rewizja wydania jest scalana do `release-X.Y.Z`
   przez pull request: wersja w `Cargo.toml` i pozostałych polach wersji,
   nagłówki plików zmienionych plików oraz sekcja `[X.Y.Z]` pliku
   [CHANGELOG.md](../../CHANGELOG.md) utworzona z `[Unreleased]`.
4. Pełna kontrola i ciągła integracja przechodzą dla czoła `release-X.Y.Z`.
   Pełna kontrola to
   [tools/release/full-check.sh](../../tools/release/full-check.sh) (zob.
   [Pełna kontrola](#the-full-check)); jej podsumowanie nie zawiera `FAIL`.
5. Artefakty wydania są budowane z tej rewizji i podpisywane, jak opisuje
   [tools/release/README.md](../../tools/release/README.md), a następnie
   sprawdzane: sumy, podpisy, uruchomienie w każdym obsługiwanym systemie.
6. Wydanie jest zatwierdzane. Następnie, w jednym kroku:
   - podpisany znacznik opisany `vX.Y.Z` jest tworzony na czole
     `release-X.Y.Z` i wypychany;
   - pull request `release-X.Y.Z` → `main` jest scalany rewizją scalającą, tak
     aby drzewo `main` było równe drzewu `vX.Y.Z`, a znacznik pozostał w
     historii `main`;
   - GitHub Release `vX.Y.Z` jest publikowany ze znacznika wraz z artefaktami.
7. Pull requesty scalone przez wydanie i gałęzie robocze, z których pochodziły,
   są zamykane i usuwane.
8. Gałąź `release-X.Y.Z` jest usuwana po scaleniu do `main`, a gałąź
   następnego wydania, `release-X.Y.(Z+1)`, o ile następna wersja nie zostanie
   ustalona inaczej, jest tworzona z `main` w tym samym kroku, tak aby w każdej
   chwili była otwarta jedna gałąź wydania.

Nic nie jest scalane do `main` bez wydania, a żadne wydanie nie jest publikowane
bez scalenia do `main`.

## Pełna kontrola {#the-full-check}

Kontrole pull requesta kończą się w kilka sekund. Budowanie, testy,
dokumentacja, audyt zależności, skan higieny i workflow powiązań
(`bindings-*.yml`, które działają dopiero po scaleniu do `main` albo do gałęzi
wydania) wykonują się w pełni później, więc wada, którą wykryją tylko one,
pojawiłaby się na `main` po scaleniu. Wydanie 0.1.5 zostało scalone z
nieaktualnym `bindings/python/src/nurt/types.py`, przez co workflow
`python-binding` zawiódł na `main`; zadanie higieny `Repository content` także
przekroczyło tam limit czasu.

Reguła: **wydanie jest scalane do `main` dopiero po zielonej pełnej kontroli na
czole `release-X.Y.Z`.** Pełna kontrola to skrypt `tools/release/full-check.sh`
uruchomiony na czystym drzewie tego czoła. Wywołuje program `danaco-git-test` z zakresem
`release`, a program uruchamia kroki należące do Nurta skryptem `tests/run-all.sh`:

```sh
tools/release/full-check.sh
```

Skrypt `tests/run-all.sh` wykonuje kroki `head`, `fmt`, `patterns` (odświeżenie wzorców kontraktów,
golden, korpusu, skrótów i definicji narzędzi, które nie może niczego zmienić),
`clippy`, `build`, `test`, `doctest`, `differential`, `conformance`, `doc`,
`docgen-repository`, `deny`, `advisories`, `hygiene-content`, `hygiene-style`,
`hygiene-headers`, `shell-scripts`,
`actionlint`, `release-tests`, następnie kontrole, które workflow powiązań
wykonują po scaleniu (`bindings-python-types`, `bindings-python-test`,
`bindings-python-mypy`, `bindings-python-ruff`, `bindings-node`, `bindings-go`,
`bindings-dotnet`, `bindings-java`) oraz `generated-files`, który kończy się
błędem, gdy opcja `--check` generatora jest użyta w `tools`, w workflow albo w
`bindings/*/tools` bez kroku, który ją uruchamia. Każdy krok zapisuje
`<krok>.log` w katalogu wyjściowym; `summary.txt` ma jeden wiersz na krok
(`PASS`, `FAIL` albo `SKIP`), a `exit-code.txt` zawiera kod wyjścia, który jest
równy 0 tylko wtedy, gdy żaden krok nie zawiódł. Krok jest pomijany wyłącznie
wtedy, gdy brakuje narzędzia, którego potrzebuje, a podsumowanie podaje to
narzędzie; osoba scalająca akceptuje każde `SKIP` albo instaluje narzędzie i
uruchamia krok ponownie.

Nowy workflow uruchamiany po scaleniu, nowy plik generowany z opcją `--check` i
nowy workflow powiązań są dodawane do `tests/run-all.sh` w tym samym pull requeście; w
przeciwnym razie zawodzi `packaging/tests/test_run_all.py`.

## Poprawka opublikowanego wydania {#fix-of-a-published-release}

Wada bieżącego wydania jest poprawiana przez pull request z gałęzi `fix/<topic>`
do otwartej gałęzi `release-X.Y.Z`. Poprawka, która nie może czekać na
zaplanowaną zawartość tego wydania, jest publikowana przez wcześniejsze wydanie
otwartej gałęzi w kolejności opisanej wyżej; praca, która nie jest gotowa,
pozostaje na swoim pull requeście i jest kontynuowana w gałęzi następnego
wydania. Żaden pull request nie scala poprawki bezpośrednio do `main` i obok
otwartej gałęzi wydania nie jest otwierana druga.

Opublikowany znacznik i opublikowane wydanie nie są zmieniane. Poprawka wady
znalezionej po publikacji jest opisana pod `### Fixed` w sekcji wydania, które
ją zawiera, w [CHANGELOG.md](../../CHANGELOG.md).

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
