<!-- case: 1 P1 -->
[texto][id]

[id]: https://ejemplo.org

<!-- case: 2 P1 -->
[texto][]

[texto]: https://ejemplo.org

<!-- case: 3 P1 -->
[texto]

[texto]: https://ejemplo.org

<!-- case: 4 P1 -->
[texto][falta]

<!-- case: 5 P1 -->
[x][id]

[id]: https://primera
[id]: https://segunda

<!-- case: 6 P1 -->
![alt][img]

[img]: https://ejemplo.org/a.png

<!-- case: 7 P1 -->
[a][id]

[id]: https://ejemplo.org "Título"

<!-- case: 8 P1 -->
<https://ejemplo.org>

<!-- case: 9 P1 -->
<mailto:a@ejemplo.org>

<!-- case: 10 P1 -->
<a@ejemplo.org>

<!-- case: 11 P1 -->
Mira https://ejemplo.org/fin

<!-- case: 12 P1 -->
Mira http://ejemplo.org

<!-- case: 13 P1 -->
Mira www.ejemplo.org

<!-- case: 14 P1 -->
Escribe a a@ejemplo.org

<!-- case: 15 P1 -->
Mira https://ejemplo.org/fin.

<!-- case: 16 P1 -->
(ver https://ejemplo.org/P_(v2))

<!-- case: 17 P1 -->
`https://no.example`

<!-- case: 18 P1 -->
[https://etiqueta.example](https://destino.example)

<!-- case: 19 P1 -->
- [texto][id]

[id]: https://ejemplo.org

<!-- case: 20 P1 -->
[id]: https://ejemplo.org

[texto][id]

<!-- case: 21 P1 -->
[texto][id]

[id]: https://ejemplo.org

<!-- case: 22 P1 -->
<https://ejemplo.org?q=1&x=2>

<!-- case: 23 P1 -->
www.ejemplo.org/ruta

<!-- case: 24 P1 -->
[a][id] y [b][id]

[id]: https://ejemplo.org

<!-- case: 25 P1 -->
[*énfasis*][id]

[id]: https://ejemplo.org

<!-- case: 26 P2 -->
***x***

<!-- case: 27 P2 -->
**a *b* c**

<!-- case: 28 P2 -->
~~a **b**~~

<!-- case: 29 P2 -->
~x~

<!-- case: 30 P2 -->
**sin cierre

<!-- case: 31 P2 -->
~~sin cierre

<!-- case: 32 P2 -->
a*b*c

<!-- case: 33 P2 -->
a_b_c

<!-- case: 34 P2 -->
__negrita__

<!-- case: 35 P2 -->
_cursiva_

<!-- case: 36 P2 -->
``a ` b``

<!-- case: 37 P2 -->
` a `

<!-- case: 38 P2 -->
`` `` ``

<!-- case: 39 P2 -->
&amp; &lt; &gt;

<!-- case: 40 P2 -->
&#65;

<!-- case: 41 P2 -->
&#x42;

<!-- case: 42 P2 -->
&desconocida;

<!-- case: 43 P2 -->
<span class="x">hola</span>

<!-- case: 44 P2 -->
<!-- comentario -->

<!-- case: 45 P2 -->
\*no cursiva\*

<!-- case: 46 P2 -->
\|

<!-- case: 47 P2 -->
`\*`

<!-- case: 48 P2 -->
~~a *b*~~

<!-- case: 49 P2 -->
foo__bar__

<!-- case: 50 P2 -->
&#x110000;

<!-- case: 51 P3 -->
línea uno
línea dos
línea tres

<!-- case: 52 P3 -->
línea uno  
ínea dos

<!-- case: 53 P3 -->
línea uno\
ínea dos

<!-- case: 54 P3 -->
- elemento
  continuación

<!-- case: 55 P3 -->
- elemento
  - sublista

<!-- case: 56 P3 -->
1) primero
2) segundo

<!-- case: 57 P3 -->
3. tercero
4. cuarto

<!-- case: 58 P3 -->
> línea 1
> línea 2

<!-- case: 59 P3 -->
> cita
>> anidada

<!-- case: 60 P3 -->
> - lista
> - segunda

<!-- case: 61 P3 -->
> ## Encabezado

<!-- case: 62 P3 -->
> ```rust
> fn x() {}
> ```

<!-- case: 63 P3 -->
    código
    más

<!-- case: 64 P3 -->
- [x] hecha
- [ ] pendiente

<!-- case: 65 P3 -->
- [ ] padre
  - [x] hija

<!-- case: 66 P3 -->
párrafo

---

párrafo

<!-- case: 67 P3 -->
Título
===

<!-- case: 68 P3 -->
Subtítulo
---

<!-- case: 69 P3 -->
---

<!-- case: 70 P3 -->
# h1
## h2
### h3
#### h4
##### h5
###### h6

<!-- case: 71 P3 -->
- uno

  segundo párrafo

<!-- case: 72 P3 -->
- uno
continuación perezosa

<!-- case: 73 P3 -->
- a
- b
- c

<!-- case: 74 P3 -->
- a

- b

<!-- case: 75 P3 -->
~~~
código
~~~

<!-- case: 76 P3 -->
````
```
````

<!-- case: 77 P3 -->
```
sin cierre

<!-- case: 78 P3 -->
```
	cc main.c
```

<!-- case: 79 P3 -->
<div>
hola
</div>

<!-- case: 80 P3 -->
texto <span>x</span> final

<!-- case: 81 P4 -->
| a | b |
|---|---|
| 1 | 2 |

<!-- case: 82 P4 -->
| a | b | c |
|:--|:--:|--:|
| 1 | 2 | 3 |

<!-- case: 83 P4 -->
| a | b |
|---|---|
| x \| y | z |

<!-- case: 84 P4 -->
| a | b |
|---|---|
| `x|y` | z |

<!-- case: 85 P4 -->
| a | b |
|---|---|
| solo |

<!-- case: 86 P4 -->
| a | b |
|---|---|
| 1 | 2 | 3 |

<!-- case: 87 P4 -->
| a | b | |
|---|---|---|
| 1 | 2 |

<!-- case: 88 P4 -->
| **a** | `b` |
|---|---|
| *c* | ~~d~~ |

<!-- case: 89 P4 -->
| a | b |
|---|---|
| [x](u) | y |

<!-- case: 90 P4 -->
| a | b |
|---|---|
| 1 | 2 |

texto

<!-- case: 91 P4 -->
- item | no tabla

<!-- case: 92 P4 -->
| a | b |
|---|---|

<!-- case: 93 P4 -->
| a | b |
|---|
| 1 | 2 |

<!-- case: 94 P4 -->
| a | b |
|---|---|
| | |

<!-- case: 95 P4 -->
| a | b |
| 1 | 2 |

<!-- case: 96 P5 -->
Texto[^n]

[^n]: Nota

<!-- case: 97 P5 -->
B[^b] A[^a]

[^a]: A
[^b]: B

<!-- case: 98 P5 -->
Texto[^n]

[^n]: Uno

    Dos

<!-- case: 99 P5 -->
Texto[^falta]

<!-- case: 100 P5 -->
Texto

[^sin-uso]: No usada

<!-- case: 101 P5 -->
Texto[^n]

[^n]: **negrita** y `código`

<!-- case: 102 P5 -->
Texto[^n]

[^n]: [enlace](https://ejemplo.org)

<!-- case: 103 P5 -->
A[^n] B[^n]

[^n]: Nota

<!-- case: 104 P5 -->
Texto[^n]

[^n]: ```
    código
    ```

<!-- case: 105 P5 -->
[^n]: Nota

Texto[^n]

<!-- case: 106 P6 -->
```rust
fn main() { let x: u32 = 1; }
```

<!-- case: 107 P6 -->
```python
def f():
    return 1
```

<!-- case: 108 P6 -->
```javascript
const x = 1;
```

<!-- case: 109 P6 -->
```json
{"a": true}
```

<!-- case: 110 P6 -->
```toml
clave = "valor"
```

<!-- case: 111 P6 -->
```yaml
clave: valor
```

<!-- case: 112 P6 -->
```bash
echo "hola"
```

<!-- case: 113 P6 -->
```c
int main() { return 0; }
```

<!-- case: 114 P6 -->
```sql
SELECT * FROM t;
```

<!-- case: 115 P6 -->
```desconocido
texto
```

<!-- case: 116 TX -->


<!-- case: 117 TX -->
   

<!-- case: 118 TX -->
canción ñandú

<!-- case: 119 TX -->
emoji 😀 y símbolos ✓

<!-- case: 120 TX -->
xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx

<!-- case: 121 TX -->
# encabezado sin espacio

<!-- case: 122 TX -->
## encabezado ##

<!-- case: 123 TX -->
párrafo



párrafo

<!-- case: 124 TX -->
-item sin espacio

<!-- case: 125 TX -->
1.sin espacio

<!-- case: 126 TX -->
>

<!-- case: 127 TX -->
```a`b
x
```

<!-- case: 128 TX -->
[]()

<!-- case: 129 TX -->
![](a.png)

<!-- case: 130 TX -->
[a [b] c](u)

<!-- case: 131 TX -->
\[no enlace\]

<!-- case: 132 TX -->
<div>sin cierre

<!-- case: 133 TX -->
&amp sin punto y coma

<!-- case: 134 TX -->
~~~a~~~

<!-- case: 135 TX -->
**a *b** c*

<!-- case: 136 TX -->
|

<!-- case: 137 TX -->
fin \

<!-- case: 138 TX -->
[X][ID]

[id]: https://ejemplo.org

<!-- case: 139 TX -->
[x][ id ]

[id]: https://ejemplo.org

<!-- case: 140 TX -->
A[^n] B[^n]

[^n]: Nota
[^n]: Otra

<!-- case: 141 TX -->
A[^N]

[^n]: Nota

<!-- case: 142 TX -->
**https://ejemplo.org**

<!-- case: 143 TX -->
https://a.example y https://b.example

<!-- case: 144 TX -->
> línea  
> otra

<!-- case: 145 TX -->
- [x] **hecha**
- [ ] `pendiente`

<!-- case: 146 TX -->
> cita

- lista

<!-- case: 147 TX -->
| a |
|---|
| 1 |

## fin

<!-- case: 148 TX -->
texto con <b>html</b> y &amp; entidad

<!-- case: 149 TX -->
````rust
```
````

<!-- case: 150 TX -->
1. uno
   1. uno.uno
      1. uno.uno.uno
