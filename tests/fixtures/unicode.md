# Fichero de prueba Unicode

Documento de regresión de la spec `009-unicode-glyph-coverage`. Cada sección
cubre una categoría. Las limitaciones conocidas están separadas al final y no
forman parte de los criterios de éxito (FR-017).

## Latín compuesto

Árbol, cañón, pingüino, ñandú, Çedilla, déjà vu, naïve, façade.

## Latín descompuesto

Acento separado: e + U+0301 → e◌́ ; a + U+0308 → a◌̈.

## Símbolos tipográficos

“Comillas tipográficas”, ‘simples’, «guillemets», — guion largo, – guion corto,
… puntos suspensivos, € euro, £ libra, © copyright, ® registrada, ™ marca.

## Griego

Καλημέρα κόσμε. Ελληνικά γράμματα: αβγδεζηθικλμνξοπρστυφχψω.

## Cirílico

Здравствуйте. Русский текст: абвгдеёжзийклмнопрстуфхцчшщъыьэюя.

## CJK

Chino: 你好世界，这是一个测试。
Japonés: こんにちは世界。カタカナもひらがなも。
Coreano: 안녕하세요 세계. 한글 테스트.

## Símbolos matemáticos y flechas

→ ← ↑ ↓ ⇒ ⇐ ⇔ ≤ ≥ ≠ ≈ ≡ ± × ÷ ∑ ∏ √ ∞ ∈ ∉ ∀ ∃

## Caracteres de caja

```text
┌───────────┐
│  caja     │
├─────┬─────┤
│ uno │ dos │
└─────┴─────┘
```

## Casillas

☐ casilla vacía, ☑ casilla marcada, ✔ visto.

## Emojis simples

😀 🚀 ⚠ ❤ 🎉 👍 📄 🔧 ✅ 🧡 🦐 ✈️

## Caracteres de ancho cero

Palabra​con​ZWSP y unión de emoji‍entre zero-width joiner. Selector de
variación tras el corazón: ❤️. BOM a mitad de palabra: ﻿.

## Secuencias compuestas (feature 010 — Opción A)

Estas filas se representan con una única forma visual simplificada y forman
parte de SC-001 de la spec `010`; el texto original se conserva para búsqueda
y copia (FR-002, FR-003).

- Modificador de tono: 👍🏽
- Secuencia con unión: 👨‍👩‍👧
- Bandera: 🇪🇸

## Limitaciones conocidas

Estas filas se documentan como limitaciones (FR-009, FR-016) y no forman parte
de SC-001.

- Símbolo fuera de las fuentes incluidas: ✘
