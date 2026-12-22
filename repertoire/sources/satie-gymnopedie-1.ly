\version "2.24.0"

%% Gymnopédie No. 1 (Erik Satie, 1888).
%% Based on the Mutopia Project edition by Evin Robertson (CC0 1.0), with the
%% left-hand accompaniment chords written on the lower staff so each hand can
%% be practised separately.

\header {
  title = "Gymnopédie No. 1"
  composer = "Erik Satie"
  copyright = "CC0 1.0"
}

upper = \relative c'' {
  \clef treble
  \key d \major
  \time 3/4

  \repeat volta 2 {
    r2. |
    r2. |
    r2. |
    r2. |
    r4 fis a |
    g4 fis cis |
    b4 cis d |
    a2. |
    fis2. ~ |
    fis2. ~ |
    fis2. ~ |
    fis2. |
    r4 fis' a |
    g4 fis cis |
    b4 cis d |
    a2. |
    cis2. |
    fis2. |
    e,2. ~ |
    e2. ~ |
    e2. |
    a4 b c |
    e4 d b |
    d4 c b |
    d2. ~ |
    d2 d4 |
    e4 f g |
    a4 c, d |
    e4 d b |
    d2. ~ |
    d2 d4 |
  }
  \alternative {
    {
      g2. |
      fis2. |
      b,4 a b |
      cis4 d e |
      cis4 d e |
      fis,2. |
      <c e a c>2. |
      <d fis a d>2. |
    }
    {
      g2. |
      f2. |
      b,4 c f |
      e4 d c |
      e4 d c |
      f,2. |
      <c e a c>2. |
      <d f a d>2. |
    }
  }
  \bar "|."
}

lower = {
  \clef bass
  \key d \major
  \time 3/4

  \repeat volta 2 {
    g,4 <b d' fis'>2 |
    d,4 <a cis' fis'>2 |
    g,4 <b d' fis'>2 |
    d,4 <a cis' fis'>2 |
    g,4 <b d' fis'>2 |
    d,4 <a cis' fis'>2 |
    g,4 <b d' fis'>2 |
    d,4 <a cis' fis'>2 |
    g,4 <b d'>2 |
    d,4 <a cis'>2 |
    g,4 <b d'>2 |
    d,4 <a cis'>2 |
    g,4 <b d' fis'>2 |
    d,4 <a cis' fis'>2 |
    g,4 <b d' fis'>2 |
    d,4 <a cis' fis'>2 |
    fis,4 <a cis' fis'>2 |
    b,,4 <b d' fis'>2 |
    e,4 <g b>2 |
    e,4 <b d' g'>2 |
    d,4 <f a d'>2 |
    a,,4 <a c' e'>2 |
    d,4 <g b e'>2 |
    d,4 <d g b e'>2 |
    d,4 <c e a d'>2 |
    d,4 <c fis a d'>2 |
    d,4 <a c' f'>2 |
    d,4 <a c' e'>2 |
    d,4 <d g b e'>2 |
    d,4 <c e a d'>2 |
    d,4 <c fis a d'>2 |
  }
  \alternative {
    {
      e,4 <b e'>2 |
      fis,4 <a cis' fis'>2 |
      b,,4 <b d' fis'>2 |
      e,4 <cis' e' a'>2 |
      e,4 <a cis' fis' a'>2 |
      e,4 <a b d'> <b d' e' g'> |
      <a, g'>2. |
      <d, a, d>2. |
    }
    {
      e,4 <b e'>2 |
      e,4 <a d' a'>2 |
      e,4 <a c'>2 |
      e,4 <e' a'>2 |
      e,4 <a f' a'>2 |
      e,4 <a b d'> <b d' e' g'> |
      <a, g'>2. |
      <d, a, d>2. |
    }
  }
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
  \midi { \tempo 4 = 72 }
}
