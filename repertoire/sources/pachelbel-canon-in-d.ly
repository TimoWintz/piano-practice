\version "2.24.0"

%% Canon in D (Johann Pachelbel).
%% A level 3 piano arrangement for piano-practice built over the eight-chord
%% ground bass (D - A - Bm - F#m - G - D - G - A), progressing from the
%% cantabile theme through eighth-note and sixteenth-note variations.
%% Dedicated to the public domain under CC0 1.0.

\header {
  title = "Canon in D"
  composer = "Johann Pachelbel"
  arranger = "piano-practice"
  copyright = "CC0 1.0"
}

upper = {
  \clef treble
  \key d \major
  \time 4/4

  %% Bars 1-4: Opening cantabile theme
  fis''2-5 e''-4 |
  d''2-3 cis''-2 |
  b'2-1 a'-2 |
  b'2-3 cis''-4 |

  %% Bars 5-8: Counter-melody in quarters
  d''2-5 cis''-4 |
  b'2-3 a'-2 |
  g'2-1 fis'-2 |
  g'2-3 e'-1 |

  %% Bars 9-12: Flowing quarter-note theme
  d''4-3 fis''-5 a''-5 g''-4 |
  fis''4-3 d''-1 fis''-4 e''-3 |
  d''4-2 b'-1 d''-3 a''-5 |
  g''4-4 b''-5 a''-4 g''-3 |

  %% Bars 13-16: Eighth-note variation
  fis''8-3 d''-1 e''-2 cis''-1 d''-2 fis''-4 a''-5 a'-1 |
  b'8-2 g''-5 fis''-4 e''-3 fis''-4 d''-2 cis''-1 d''-2 |
  b'8-1 d''-2 g''-5 fis''-4 e''-3 d''-2 cis''-1 b'-2 |
  b'8-1 d''-3 g''-5 fis''-4 e''-3 d''-2 cis''-1 e''-3 |

  %% Bars 17-20: Iconic sixteenth-note variation
  fis''16-3 d''-1 e''-2 fis''-3 e''-2 cis''-1 d''-2 e''-3 d''-2 b'-1 cis''-2 d''-3 cis''-2 a'-1 b'-2 cis''-3 |
  b'16-1 d''-3 cis''-2 b'-1 a'-2 g'-1 fis'-2 g'-3 a'-4 fis'-2 g'-3 a'-4 g'-3 b'-5 a'-4 g'-3 |
  b'16-2 g'-1 a'-2 b'-3 a'-2 fis'-1 g'-2 a'-3 g'-2 b'-4 a'-3 g'-2 fis'-1 a'-3 g'-2 fis'-1 |
  g'16-1 b'-3 a'-2 g'-1 fis'-2 e'-1 d'-2 fis'-4 e'-3 g'-5 fis'-4 e'-3 cis'-2 e'-4 d'-3 cis'-2 |

  %% Bars 21-25: Lyrical recap and closing cadence
  <a' fis''>2 <e' e''> |
  <d' d''>2 <cis' cis''> |
  <b b'>2 <a a'> |
  <b b'>2 <cis' cis''> |
  <d' fis' a' d''>1 |
  \bar "|."
}

lower = {
  \clef bass
  \key d \major
  \time 4/4

  %% Bars 1-4: Ground bass with fifths
  d4-5 a-1 a,-5 e-1 |
  b,4-5 fis-1 fis,-5 cis-1 |
  g,4-5 d-1 d,-5 a,-1 |
  g,4-5 d-1 a,-5 e-1 |

  %% Bars 5-8: Ground bass with triad arpeggios
  d8-5 a-2 d'-1 a a,-5 e-2 a-1 e |
  b,8-5 fis-2 b-1 fis fis,-5 cis-2 fis-1 cis |
  g,8-5 d-2 g-1 d d,-5 a,-2 d-1 a, |
  g,8-5 d-2 g-1 d a,-5 e-2 a-1 e |

  %% Bars 9-12: Ground bass with triad arpeggios
  d8-5 a-2 d'-1 a a,-5 e-2 a-1 e |
  b,8-5 fis-2 b-1 fis fis,-5 cis-2 fis-1 cis |
  g,8-5 d-2 g-1 d d,-5 a,-2 d-1 a, |
  g,8-5 d-2 g-1 d a,-5 e-2 a-1 e |

  %% Bars 13-16: Ground bass with steady chords
  d4-5 <fis-3 a-1> a,-5 <e-3 a-1> |
  b,4-5 <d-3 fis-1> fis,-5 <cis-3 fis-1> |
  g,4-5 <b,-3 d-1> d,-5 <a,-3 d-1> |
  g,4-5 <b,-3 d-1> a,-5 <e-3 g-1> |

  %% Bars 17-20: Ground bass supporting sixteenth-note variation
  d4-5 <fis-3 a-1> a,-5 <e-3 a-1> |
  b,4-5 <d-3 fis-1> fis,-5 <cis-3 fis-1> |
  g,4-5 <b,-3 d-1> d,-5 <a,-3 d-1> |
  g,4-5 <b,-3 d-1> a,-5 <e-3 g-1> |

  %% Bars 21-25: Flowing close
  d8-5 a-2 d'-1 a a,-5 e-2 a-1 e |
  b,8-5 fis-2 b-1 fis fis,-5 cis-2 fis-1 cis |
  g,8-5 d-2 g-1 d d,-5 a,-2 d-1 a, |
  g,8-5 d-2 g-1 d a,-5 e-2 a-1 e |
  <d, a, d>1 |
  \bar "|."
}

\score {
  \new PianoStaff <<
    \new Staff = "upper" \upper
    \new Staff = "lower" \lower
  >>
  \layout { }
  \midi { \tempo 4 = 68 }
}
