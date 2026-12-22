\version "2.24.0"

%% Swan Lake (Main Theme, Act II Scene No. 10) by Pyotr Ilyich Tchaikovsky.
%% A level 3 piano arrangement in the original key of B minor with sweeping
%% broken-chord left-hand accompaniment. Dedicated to the public domain
%% under CC0 1.0.

\header {
  title = "Swan Lake (Main Theme)"
  composer = "Pyotr Ilyich Tchaikovsky"
  arranger = "piano-practice"
  copyright = "CC0 1.0"
}

upper = {
  \clef treble
  \key b \minor
  \time 4/4

  %% Bars 1-4: Opening oboe theme
  fis''2-5 b'8-1 cis''-2 d''-3 e''-4 |
  fis''4.-5 d''8-3 fis''4.-5 d''8-3 |
  fis''4.-5 b'8-1 d''-3 b'-2 g'-1 d''-4 |
  b'2.-2 r4 |

  %% Bars 5-8: Rising sequence into D major and G major
  cis''8-2 d''-3 e''-4 fis''-5 g''4.-5 e''8-3 |
  cis''4-2 g''-5 fis''2-4 |
  d''8-1 e''-2 fis''-3 g''-4 a''4.-5 fis''8-3 |
  d''4-1 a''-5 g''2-4 |

  %% Bars 9-12: Dramatic climax and return to dominant
  e''8-1 fis''-2 g''-3 a''-4 b''4.-5 g''8-3 |
  e''4-1 b''-5 ais''2-4 |
  fis''4.-5 d''8-3 b'4-1 d''-3 |
  cis''4.-2 d''8-3 cis''2-2 |

  %% Bars 13-16: Return of main theme and close
  fis''2-5 b'8-1 cis''-2 d''-3 e''-4 |
  fis''4.-5 d''8-3 fis''4.-5 d''8-3 |
  fis''4.-5 b'8-1 d''-3 b'-2 g'-1 d''-4 |
  <d' fis' b'>1 |
  \bar "|."
}

lower = {
  \clef bass
  \key b \minor
  \time 4/4

  %% Bars 1-4: Harp-like broken chords in B minor
  b,,8-5 fis,-3 b,-2 d-1 b,, fis, b, d |
  b,,8 fis, b, d b,, fis, b, d |
  b,,8 fis, b, d g,,-5 d,-3 g,-2 b,-1 |
  e,8-5 b,-2 e-1 b, fis,-5 cis-2 fis-1 cis |

  %% Bars 5-8: Em7 - A7 - D - D7 - G
  e,8-5 b,-3 e-2 g-1 e, b, e g |
  a,,8-5 e,-3 g,-2 cis-1 d,-5 a,-3 d-2 fis-1 |
  d,8-5 a,-3 d-2 fis-1 d, a, d fis |
  d,8-5 a,-3 c-2 fis-1 g,,-5 d,-3 g,-2 b,-1 |

  %% Bars 9-12: Em - F#7 - Bm - F#7
  e,8-5 b,-3 e-2 g-1 e, b, e g |
  cis,8-5 g,-3 b,-2 e-1 fis,,-5 cis,-3 fis,-2 ais,-1 |
  b,,8-5 fis,-3 b,-2 d-1 b,, fis, b, d |
  fis,,8-5 cis,-3 fis,-2 ais,-1 fis,, cis, fis, ais, |

  %% Bars 13-16: Return and final cadence
  b,,8-5 fis,-3 b,-2 d-1 b,, fis, b, d |
  b,,8 fis, b, d b,, fis, b, d |
  b,,8 fis, b, d g,,-5 d,-3 g,-2 b,-1 |
  <b,, fis, b,>1 |
  \bar "|."
}

\score {
  \new PianoStaff <<
    \new Staff = "upper" \upper
    \new Staff = "lower" \lower
  >>
  \layout { }
  \midi { \tempo 4 = 72 }
}
