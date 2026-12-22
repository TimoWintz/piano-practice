\version "2.24.0"

%% Arabesque, op. 100 no. 2 (Friedrich Burgmüller).
%% Based on the Collection Litolff (19th century) edition typeset by
%% Bas Wassink for the Mutopia Project under CC0 1.0.

\header {
  title = "Arabesque, op. 100 no. 2"
  composer = "Friedrich Burgmüller"
  copyright = "CC0 1.0"
}

upper = \relative c'' {
  \clef treble
  \key a \minor
  \time 2/4

  r2 |
  r2 |

  \repeat volta 2 {
    a16-1 b c b a8-. r |
    a16 b c d e8-. r |
    d16-1 e f g a8-. r |
    a16-1 b c d e8-. r |
    r8 e,-.-3 e f |
    d8-. r d4 ~ |
    d8 g d e |
  }
  \alternative {
    { c8-. r e4-5 | }
    { c4 c'8-. r | }
  }

  \repeat volta 2 {
    e,4.-5 b8 |
    c4. a8 |
    e'4. b8 |
    c4. a8 |
    a'4. e8-2 |
    f4. e8 |
    d8 c-3 b a |
    gis4 e'-5 |
    a,16-1 b c b a8-. r |
    a16 b c d e8-. r |
    d16-1 e f g a8-. r |
    a16-1 b c d e8-. r |
    r8 b,-.-2 b c |
    a4 e' ~ |
    e8 b-. b c |
  }
  \alternative {
    { a2 | }
    { a16 b c b a8-. r | }
  }

  d16-1 e f g a8-. r |
  a16-1 b c b a8-. r |
  d16-1 e f g a8-. r |
  e,,16 d c b a8-. r |
  <c' a'>2 |
  \bar "|."
}

lower = \relative c' {
  \clef bass
  \key a \minor
  \time 2/4

  <a c e>4-. <a c e>-. |
  <a c e>4-. <a c e>-. |

  \repeat volta 2 {
    <a c e>4 <a c e> |
    <a c e>4 <a c e> |
    <a d f>4 <a d f> |
    <a c e>4 <a c e> |
    <g-1 c-3 e-5>4 <g c e> |
    <g b f'>4 <g b f'> |
    <g b f'>4 <g b f'> |
  }
  \alternative {
    { <c e>8 r e4 | }
    { <c e>4. r8 | }
  }

  \repeat volta 2 {
    gis16-3 a b a gis8-. r |
    a16-5 b c d e8-. r |
    gis,16-3 a b a gis8-. r |
    a16-5 b c d e8-. r |
    cis16-3 d e d cis8-. r |
    \clef treble
    d16-5 e f g a8-. g |
    f8-1 e d dis |
    e8 d! c b |
    \clef bass
    <a c e>4 <a c e> |
    <a c e>4 <a c e> |
    <a d f>4 <a d f> |
    <a c e>4 <a c e> |
    <a d e>4 <a d e> |
    <a c e>4 <a c e> |
    <a d e>4 <a d e> |
  }
  \alternative {
    { <a c e>4 <a c e> | }
    { <a c e>4 <a c e> | }
  }

  <a d f>4 <a d f> |
  <a c e>4 <a c e> |
  <a d f>4 <a d f> |
  e16 d c b a8-. r |
  <a' e'>2 |
  \bar "|."
}

\score {
  \new PianoStaff <<
    \new Staff = "upper" \upper
    \new Staff = "lower" \lower
  >>
  \layout { }
}

\score {
  \unfoldRepeats {
    \new PianoStaff <<
      \new Staff = "upper" \upper
      \new Staff = "lower" \lower
    >>
  }
  \midi { \tempo 4 = 120 }
}
