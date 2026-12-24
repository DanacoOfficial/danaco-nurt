---
command: notebook.normalize
group: notebook
summary: Dodaje brakujące identyfikatory komórek i pola nbformat 4.
since: 0.1.0
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/notebook.normalize.md -->
<!-- Responsibility:   Documents notebook.normalize.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# notebook.normalize

<a id="synopsis"></a>

## Składnia

```text
notebook.normalize <path>
```

<a id="description"></a>

## Opis

`notebook.normalize` doprowadza notatnik `path` do nbformat 4.5:

- `nbformat_minor` przyjmuje wartość 5, gdy jest niższy, a brakujące
  `metadata` notatnika jest dodawane;
- każda komórka bez poprawnego identyfikatora albo z identyfikatorem, który ma
  już wcześniejsza komórka, otrzymuje nowy identyfikator złożony z ośmiu cyfr
  szesnastkowych;
- brakujące `metadata` i `source` są dodawane do komórek, a brakujące
  `outputs` i `execution_count` do komórek kodu;
- składowe, których nbformat nie dopuszcza dla danego typu komórki, są
  usuwane: `outputs` i `execution_count` komórek Markdown i raw oraz
  `attachments` komórek kodu.

Komórki, które nie wymagają żadnej z tych zmian, zachowują swój tekst. Drugie
wywołanie niczego nie zmienia i niczego nie zapisuje. Pozostałe polecenia
notatnika nigdy nie dodają identyfikatorów ani składowych do komórek, których
nie zmieniają.

Rekord `effect` zawiera licznik `cells_changed`.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `path` | `path` | wymagany | Plik notatnika. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Postać | Wejście | Wyjście |
|---|---|---|
| domyślna | `none` | `effect` |

<a id="effect"></a>

## Skutek

| Właściwość | Wartość |
|---|---|
| Kategoria | `change` |
| Skutek | `local` |
| Odwracalność | `reversible` |
| Implementacja | `builtin` |

Komórki i składowe, których zmiana nie dotyczy, zachowują swoje bajty:
kolejność kluczy, wcięcia, zapis liczb, sekwencje ucieczki i układ pliku są
zachowane, więc różnica pliku pokazuje tylko zmienione komórki. Wywołanie,
które pozostawia notatnik bez zmian, niczego nie zapisuje i nie tworzy wpisu
kosza; jego rekord `effect` ma `targets: 0`.

<a id="examples"></a>

## Przykłady

Dodanie identyfikatorów do notatnika w nbformat 4.4, którego komórki ich nie
mają:

```nurt example
notebook.normalize "/home/user/sales.ipynb"
```

Nadanie nowego identyfikatora drugiej z dwóch komórek, które mają wspólny
identyfikator `load`:

```nurt example
notebook.normalize "/home/user/sales.ipynb"
```

Dodanie `outputs` i `execution_count` do komórki kodu, której brakuje tych pól:

```nurt example
notebook.normalize "/home/user/sales.ipynb"
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_NOT_FOUND` | `path` nie istnieje | Sprawdź ścieżkę. |
| `E_PATH_RELATIVE` | `path` jest względna i nie ustawiono katalogu bazowego | Podaj ścieżkę bezwzględną albo ustaw opcję `base`. |
| `E_FORMAT` | plik nie jest poprawnym JSON, nie jest w UTF-8, nie jest w nbformat 4 albo ma powtórzone identyfikatory komórek | Napraw plik, przekonwertuj go do nbformat 4 albo uruchom `notebook.normalize` dla powtórzonych identyfikatorów. |
| `E_LIMIT` | plik jest większy niż limit tekstu | Zwiększ limit albo podziel notatnik. |
| `E_STALE` | notatnik zmienił się po odczytaniu | Odczytaj notatnik ponownie i powtórz zmianę. |

<a id="related"></a>

## Powiązane

`notebook.cells` wyświetla komórki i ich identyfikatory; `notebook.ops`
stosuje kilka zmian w jednym zapisie; `read` pokazuje notatnik jako `content`
wraz z jego komórkami. `help skill: "notebooks"` opisuje pracę z notatnikami.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
