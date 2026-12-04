<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/conventions/branches-and-releases.md -->
<!-- Responsibility:   Documents the branches, the order of a release and the state of main. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.7, 2026-12-04 -->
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

Pull request, którego bazą jest `main` i który nie jest scaleniem wydania
(na przykład aktualizacja zaproponowana przez Dependabot), jest przekierowywany
do otwartej gałęzi `release-X.Y.Z` przed przeglądem.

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

Każda inna gałąź jest niechroniona: gałęzie robocze, zmiany próbne, funkcje
eksperymentalne i równoległe poprawki, które nie są związane z kolejnością
późniejszego scalenia. Push, przepisanie historii i usunięcie są na nich
dozwolone bez pull requestu i bez kontroli.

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
uruchomiony na czystym drzewie tego czoła:

```sh
tools/release/full-check.sh --out /tmp/full-check-X.Y.Z
```

Skrypt wykonuje kroki `head`, `fmt`, `patterns` (odświeżenie wzorców kontraktów,
golden, korpusu, skrótów i definicji narzędzi, które nie może niczego zmienić),
`clippy`, `build`, `test`, `doctest`, `differential`, `doc`,
`docgen-repository`, `deny`, `advisories`, `hygiene-content`, `hygiene-style`,
`hygiene-headers`, `commits` (`origin/main..HEAD`), `shell-scripts`,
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
nowy workflow powiązań są dodawane do skryptu w tym samym pull requeście; w
przeciwnym razie zawodzi `packaging/tests/test_full_check.py`.

## Poprawka opublikowanego wydania {#fix-of-a-published-release}

Wada bieżącego wydania jest poprawiana w tej samej kolejności z następną wersją
PATCH: gałąź `fix/<topic>`, gałąź `release-X.Y.(Z+1)`, rewizja wydania, znacznik,
scalenie do `main` i GitHub Release.

Poprawka, która nie czeka na otwarte wydanie (poza kolejnością), trafia ze swojej
niechronionej gałęzi `fix/<topic>` do `main` przez pull request z tymi samymi
wymaganymi kontrolami. Pull request zawiera rewizję wydania następnej wersji
PATCH, a jego scalenie jest publikowane jako to wydanie w tym samym kroku, tak aby
`main` pozostało równe bieżącemu wydaniu. Otwarta gałąź `release-X.Y.Z` bierze
wtedy `main` przez scalenie i kontynuuje bez zmian.

Opublikowany znacznik i opublikowane wydanie nie są zmieniane. Wada znaleziona po
publikacji jest wymieniana pod `### Known issues` w sekcji wydania w
[CHANGELOG.md](../../CHANGELOG.md) do wydania, które ją poprawia.
