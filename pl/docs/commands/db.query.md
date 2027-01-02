---
command: db.query
group: documents
summary: Uruchamia jedną instrukcję SQL, która tylko czyta, na serwerze PostgreSQL, MariaDB lub MySQL, w transakcji tylko do odczytu, i zwraca jej wiersze.
since: 0.1.16
---
<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/db.query.md -->
<!-- Responsibility:   Documents db.query. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-30 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# db.query

<a id="synopsis"></a>

## Składnia

```text
db.query <engine> <query> url_env: <text>
```

<a id="description"></a>

## Opis

`db.query` uruchamia jedną instrukcję, która tylko czyta (`SELECT`, `VALUES`, `SHOW`, `EXPLAIN` bez `ANALYZE`, `WITH` niezmieniające danych), na serwerze PostgreSQL, MariaDB lub MySQL i tworzy jeden rekord `row` na wiersz wyniku. Instrukcja działa w transakcji tylko do odczytu, która jest wycofywana, więc serwer odrzuca zmianę także wtedy, gdy tekst ją ukrywa. Połączenie pochodzi ze zmiennej środowiskowej, którą wskazuje `url_env`; jej wartość nigdy nie trafia do dziennika ani do wyniku. Każda wartość wiersza jest tekstem albo null.

Instrukcja zmieniająca dane, kilka instrukcji, ukośnik wsteczny poza literałem i polecenia programu klienckiego są odrzucane, zanim polecenie dotrze do serwera.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `engine` | `enum(postgres\|mariadb\|mysql)` | wymagany | Rodzina serwera: postgres albo mariadb i mysql, które w tych poleceniach mają jeden dialekt. |
| `query` | `text` | wymagany | Jedna instrukcja SQL, która tylko czyta. |
| `url_env` | `text` | wymagany | Nazwa zmiennej środowiskowej z adresem URL bazy, na przykład postgresql://user:password@host:5432/database albo mysql://user:password@host:3306/database. Zapisywana jest tylko nazwa; adres, użytkownik i hasło nigdy nie trafiają do dziennika ani do wyniku. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Forma | Wejście | Wyjście |
|---|---|---|
| default | `none` | `row` |

<a id="effect"></a>

## Skutek

| Właściwość | Wartość |
|---|---|
| Kategoria | `source` |
| Skutek | `read` |
| Odwracalność | `read` |
| Implementacja | `system_program` |
| Warunki odwracalności | Instrukcja działa w transakcji tylko do odczytu, która jest wycofywana; nic się nie zmienia. Połączenie jest czytane ze zmiennej środowiskowej, więc żaden adres ani hasło nie jest częścią programu. |
| External use | `system_program`: `psql`, `mysql`, `mariadb`; Program kliencki serwera wykonuje instrukcję; sekret połączenia trafia do niego w środowisku, nigdy w argumentach. |

<a id="examples"></a>

## Przykłady

Wypisz najnowsze zamówienia.

```nurt example
db.query postgres "SELECT id, total FROM orders ORDER BY id DESC LIMIT 5" url_env: "SHOP_DB"
```

Policz wiersze, które zwraca zapytanie.

```nurt example
db.query mariadb "SELECT id FROM customers WHERE active = 1" url_env: "SHOP_DB" |> count
```

Odczytaj nazwy tabel.

```nurt example
db.query mysql "SHOW TABLES" url_env: "SHOP_DB"
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_SQL` | Instrukcja zmienia dane, tekst zawiera kilka instrukcji, ukośnik wsteczny albo polecenie klienta, albo serwer ją odrzucił. | Do zmiany użyj `db.sql`; uruchom jedną instrukcję. |
| `E_NOT_FOUND` | Zmienna środowiskowa `url_env` nie jest ustawiona. | Ustaw zmienną na adres URL bazy. |
| `E_INVALID_VALUE` | Zmienna nie zawiera adresu URL tego silnika. | Zapisz adres jako `postgresql://user:password@host/database` albo `mysql://user:password@host/database`. |
| `E_EXTERNAL_MISSING` | Program kliencki nie jest zainstalowany. | Zainstaluj `psql`, `mysql` albo `mariadb`. |

<a id="related"></a>

## Powiązane

`db.sql` zmienia bazę i można go cofnąć, `sql` działa na plikach SQLite.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
