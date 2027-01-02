<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/integrators/tool-calls.md -->
<!-- Responsibility:   Documents Tool calls. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-21 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

<a id="tool-calls"></a>

# Wywołania narzędzia

<a id="arguments-and-request"></a>

## Argumenty i żądanie

Wywołanie narzędzia jest zamieniane na żądanie przez umieszczenie `program`, `ast`, `cursor`, `accept` i `params` na najwyższym poziomie, a każdego innego argumentu w `options`. `params` to obiekt z wartościami parametrów programu, który zaczyna się od `params { … }`, według nazwy: typowany JSON albo tekst, który odczytuje zadeklarowany typ, tak jak przekazuje go wiersz poleceń. Wartości są sprawdzane z deklaracją przed jakimkolwiek skutkiem, a brak wartości bez wartości domyślnej albo wartość złego typu jest błędem języka:

<!-- schema: arguments -->
```json
{"program": "find \"/home/user/app\" glob: \"**/*.go\" |> count", "limit": 20}
```

<!-- schema: request -->
```json
{"nurt": "1.0", "program": "find \"/home/user/app\" glob: \"**/*.go\" |> count", "options": {"limit": 20}}
```

Nieznany argument jest błędem wywołania: host zwraca go modelowi jako błąd narzędzia z nazwą argumentu. Żądanie z dwoma wejściami, względnym `base` lub `limit` spoza zakresu otrzymuje w raporcie błąd języka `E_ARG` wraz ze wskazówką naprawy.

<a id="result"></a>

## Wynik

Host zwraca modelowi `rendered.text` odpowiedzi; dla `format: "json"`, gdzie `rendered` nie występuje dla programu z jednego potoku, zwraca raport jako JSON; dla programu z kilku potoków `rendered.text` jest dokumentem JSON z polami `report` i `reports`. Raport z `error` (`report.error`) jest zwracany jako błąd narzędzia (`is_error: true` dla Anthropic, odpowiedź błędu dla MCP), aby model odczytał `fix` i poprawił wywołanie. Błędy języka nigdy nie zgłaszają wyjątków w wiązaniach; `raise_on_error` zmienia to dla pojedynczego wywołania.

<a id="corrections-and-accept"></a>

## Poprawki i `accept`

Konsola poprawia typowe błędy zapisu przed wiązaniem. Poprawka dotykająca celu zmiany nie jest stosowana; raport zawiera `E_AMBIGUOUS` z uszeregowanymi kandydatami. Dotyczy to błędnie napisanej nazwy polecenia, które zmienia system plików lub stan zdalny albo uruchamia program: `remvoe "/home/user/app/build"` nie jest uruchamiane, a pierwszym kandydatem jest `remove "/home/user/app/build"`. Błędnie napisana nazwa polecenia, które tylko odczytuje (`fnid`), jest poprawiana i program się wykonuje. To samo dotyczy tekstu z nieznaną sekwencją ucieczki, który dane miejsce odczytuje jako wyrażenie regularne lub ścieżkę Windows (`"\d+"`, `"C:\temp\new"`): program odczytujący jest uruchamiany z pokazaną poprawką, a program zmieniający jest proponowany jako kandydat.

<!-- schema: response -->
```json
{
  "nurt": "1.0",
  "report": {
    "nurt": "1.0",
    "status": "failed",
    "kind": "remove",
    "error": {
      "code": "E_AMBIGUOUS",
      "message": "the target of the change is ambiguous",
      "candidates": [
        {"rank": 1, "ref": "c1", "program": "remove \"/home/user/app/build\"", "why": "the directory is named by the program"},
        {"rank": 2, "ref": "c2", "program": "remove \"/home/user/app/build/*\"", "why": "the contents of the directory only"}
      ]
    }
  }
}
```

Model lub host w imieniu użytkownika akceptuje jednego kandydata wywołaniem zawierającym wyłącznie `accept`:

<!-- schema: arguments -->
```json
{"accept": "c1"}
```

Kandydat jest uruchamiany dokładnie w takiej postaci, w jakiej został wymieniony. Kandydat, który wygasł lub jest nieznany, daje `E_EXPIRED_CANDIDATE`; program należy wysłać ponownie. Host, który prosi użytkownika o potwierdzenie, pokazuje `program` i `why` każdego kandydata.

<a id="pages"></a>

## Strony

Wynik dłuższy niż `limit` rekordów kończy się `report.next_cursor`. Następną stronę odczytuje się wywołaniem zawierającym wyłącznie `cursor` (i opcjonalnie `limit`):

<!-- schema: arguments -->
```json
{"cursor": "p-7f3a-2", "limit": 100}
```

Odczyt strony nigdy nie uruchamia ponownie programu zmieniającego. Host zbierający wszystkie strony wywołuje `page` (`nurt serve`) lub powtarza wywołanie, aż `next_cursor` przestanie występować. `max_chars` ogranicza długość pojedynczych pól tekstowych; `save_to` zapisuje pełny wynik do pliku zamiast do odpowiedzi.

<a id="size-of-a-response"></a>

## Rozmiar odpowiedzi

Host otrzymuje tekst odpowiedzi w całości, w jednym wywołaniu, dopóki mieści się w budżecie `output.budget_chars` (domyślnie 4000 znaków; parametr wywołania `budget_chars` go nadpisuje). Silnik tnie każdy dłuższy tekst, także wyjście `run` i raport zmiany, chyba że wywołanie podało `max_chars` albo `save_to`; cięty tekst kończy się wierszem `[shown N of M lines, n of m chars · full: <plik> · next]` (jeden plik z pełnym tekstem i jedno wywołanie `next`; host nie tnie tekstu ponownie), a raport zawiera `continuation`. Host wysyła program `next` tylko wtedy, gdy `continuation` występuje, a `remaining` nie jest równe `0`; odpowiedź bez niego jest kompletna, a host, który wywoła `next` po niej, otrzyma `E_CONTINUATION_EXPIRED`. Wywołanie bez `limit` otrzymuje w całości do 75 rekordów lub zmian, zamiast strony po 50 i drugiego wywołania po resztę; wywołanie z `limit` otrzymuje dokładnie tyle. Serwery `nurt serve` i `nurt mcp` przekazują wyrenderowany tekst bez dzielenia, więc host, który chce większych części, ustawia `output.budget_chars` w sekcji `[output]` pliku konfiguracji albo podaje `budget_chars` w wywołaniu.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
