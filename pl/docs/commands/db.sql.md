---
command: db.sql
group: documents
summary: Zmienia bazę PostgreSQL, MariaDB lub MySQL instrukcjami SQL w jednej transakcji, zachowując kopię wierszy tabel, które zmieniają.
since: 0.1.16
---
<!-- Copyright (c) 2026 Dariusz Naharnowicz | Danaco. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/db.sql.md -->
<!-- Responsibility:   Documents db.sql. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.16, 2026-12-30 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# db.sql

<a id="synopsis"></a>

## Składnia

```text
db.sql <engine> <query> url_env: <text>
```

<a id="description"></a>

## Opis

`db.sql` uruchamia instrukcje z `query` na serwerze PostgreSQL, MariaDB lub MySQL przez jego program kliencki (`psql`, `mysql` albo `mariadb`). Połączenie nie jest częścią programu: `url_env` wskazuje zmienną środowiskową z adresem URL, na przykład `postgresql://user:password@host:5432/database`. Zapisywana jest tylko nazwa zmiennej. Adres, użytkownik i hasło nie trafiają ani do dziennika, ani do wyniku, a każda część połączenia jest usuwana z tekstu błędu.

Instrukcje działają w jednej transakcji, którą polecenie samo rozpoczyna i kończy; `BEGIN`, `COMMIT`, `ROLLBACK`, ukośnik wsteczny poza literałem i polecenia programu klienckiego są odrzucane, zanim cokolwiek się wykona.

Zanim instrukcje się wykonają, silnik odczytuje pod blokadą wszystkie wiersze każdej tabeli, którą zmienia `INSERT`, `UPDATE`, `DELETE`, `REPLACE` albo, w PostgreSQL, `TRUNCATE` jednej tabeli, i zapisuje je w kopii w swoim katalogu stanu. Kopia całej tabeli jest dokładna dla każdego typu kolumny i nie wymaga klucza; kosztem jest jej rozmiar, ograniczony do 256 MiB na tabelę. Po wykonaniu instrukcji odczytuje wiersze ponownie, co daje liczbę zmienionych wierszy i próbkę, i zapisuje SHA-256 wierszy przed zmianą i po niej. `undo` uruchamia `db.restore` kopii.

Z `preview` instrukcje działają w transakcji, która jest wycofywana: wynik podaje liczbę wierszy i próbkę wierszy, które by się zmieniły, i nic nie jest zatwierdzane.

To, czego kopia nie przywróci, jest nazywane przed wykonaniem i zapisywane jako nieodwracalne: tabele z wyzwalaczami, tabele, do których inne odwołują się z `ON DELETE CASCADE`, `SET NULL` lub `SET DEFAULT`, widoki, tabele MySQL inne niż InnoDB, tabela powyżej rozmiaru kopii i każda instrukcja spoza wymienionych (definicje obiektów, `COPY`, `WITH` zmieniające dane, `TRUNCATE` w MySQL, który zatwierdza od razu). Polecenie mimo to się wykonuje, bo o nie poproszono. Sekwencje i liczniki auto-increment nie są przywracane.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `engine` | `enum(postgres\|mariadb\|mysql)` | wymagany | Rodzina serwera: postgres albo mariadb i mysql, które w tych poleceniach mają jeden dialekt. |
| `query` | `text` | wymagany | Instrukcje SQL; polecenie jest jedną transakcją, więc BEGIN, COMMIT, ROLLBACK i polecenia programu klienckiego są odrzucane. |
| `url_env` | `text` | wymagany | Nazwa zmiennej środowiskowej z adresem URL bazy. Zapisywana jest tylko nazwa; adres, użytkownik i hasło nigdy nie trafiają do dziennika ani do wyniku. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Forma | Wejście | Wyjście |
|---|---|---|
| default | `none` | `effect`, `row` |

<a id="effect"></a>

## Skutek

| Właściwość | Wartość |
|---|---|
| Kategoria | `change` |
| Skutek | `external` |
| Odwracalność | `reversible_if_preserved` |
| Implementacja | `system_program` |
| Warunki odwracalności | Zanim instrukcje się wykonają, silnik kopiuje wszystkie wiersze każdej tabeli, którą zmienia INSERT, UPDATE, DELETE, REPLACE albo (PostgreSQL) TRUNCATE, i zapisuje sumy kontrolne przed zmianą i po niej. undo uruchamia db.restore kopii i odmawia, nic nie zmieniając, gdy tabela zmieniła się od tamtej pory. Z preview instrukcje działają w transakcji, która jest wycofywana, a wynik podaje liczbę wierszy i próbkę. Tabele z wyzwalaczami, tabele, do których inne odwołują się z ON DELETE CASCADE, SET NULL lub SET DEFAULT, widoki, tabele MySQL inne niż InnoDB i każda instrukcja spoza tych czterech są nieodwracalne, a podgląd mówi o tym przed wykonaniem. Sekwencje i liczniki auto-increment nie są przywracane. |
| External use | `system_program`: `psql`, `mysql`, `mariadb`; Program kliencki serwera wykonuje instrukcje; sekret połączenia trafia do niego w środowisku, nigdy w argumentach. |

<a id="examples"></a>

## Przykłady

Zwiększ saldo jednego konta; `undo` oddaje wiersze.

```nurt example
db.sql postgres "UPDATE accounts SET balance = balance + 10 WHERE id = 7" url_env: "SHOP_DB"
```

Policz i pokaż wiersze, które usunęłoby `DELETE`, bez zatwierdzania.

```nurt example
db.sql mariadb "DELETE FROM sessions WHERE expires < NOW()" url_env: "SHOP_DB" preview: true
```

Wypełnij tabelę instrukcją z kilku części.

```nurt example
db.sql mysql "INSERT INTO log (msg) VALUES ('a'); INSERT INTO log (msg) VALUES ('b')" url_env: "SHOP_DB"
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_SQL` | Serwer odrzucił instrukcję albo połączenie, tekst zawiera `BEGIN`, `COMMIT`, ukośnik wsteczny albo polecenie klienta, albo żadna instrukcja niczego nie zmienia. | Popraw instrukcję; komunikat nie zawiera żadnej części połączenia. |
| `E_NOT_FOUND` | Zmienna środowiskowa `url_env` nie jest ustawiona. | Ustaw zmienną na adres URL bazy. |
| `E_INVALID_VALUE` | Zmienna nie zawiera adresu URL tego silnika. | Zapisz adres jako `postgresql://user:password@host/database` albo `mysql://user:password@host/database`. |
| `E_EXTERNAL_MISSING` | Program kliencki (`psql`, `mysql` lub `mariadb`) nie jest zainstalowany. | Zainstaluj klienta tego silnika. |
| `E_LIMIT` | Tabela przekracza rozmiar kopii. | Zmieniaj tabelę częściami albo zaakceptuj, że polecenie będzie nieodwracalne, dzieląc je. |

<a id="related"></a>

## Powiązane

`db.query` czyta, `db.restore` wstawia wiersze kopii z powrotem, `sql` działa na plikach SQLite, `undo` cofa zmianę.

<!-- Copyright (c) 2026 Dariusz Naharnowicz | Danaco. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
