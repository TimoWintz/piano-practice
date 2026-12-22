\version "2.24.0"

%% Rondo Alla Turca, from Piano Sonata No. 11 in A major, K. 331 — W. A. Mozart.
%% Adapted from the Mutopia Project edition by Rune Zedeler and Chris Sawer
%% (Mutopia-2015/08/13-108), placed in the public domain under CC0 1.0
%% (https://creativecommons.org/publicdomain/zero/1.0/).
%% Converted to standard pitch names and clean volta repeats for piano-practice.

\header {
  title = "Rondo Alla Turca, from Sonata K. 331"
  composer = "Wolfgang Amadeus Mozart"
  copyright = "CC0 1.0"
}

upper = {
  \clef "treble"
  \time 2/4
  \key a \minor
  \partial 4 \repeat volta 2 { {
      b'16-4( a'16 gis'16 a'16-1 |
      c''8)-.-3 r8 d''16-3( c''16 b'16 c''16 |
      e''8)-.-4 r8 f''16-4( e''16 dis''16 e''16-1 |
      b''16-4 a''16 gis''16 a''16 b''16 a''16 gis''16 a''16 |
      c'''4)-> a''8-.-2 c'''8-.-4 |
      \grace { g''!32[( a''32)] } b''8-.-> < fis'' a'' >8-.-2-4 < e'' g'' >8-. < fis'' a'' >8-. |
      \grace { g''32[( a''32)] } b''8-.-> < fis'' a'' >8-.-2-4 < e'' g'' >8-. < fis'' a'' >8-. |
      \grace { g''32[( a''32)] } b''8-.-> < fis'' a'' >8-.-4 < e'' g'' >8-. < dis'' fis'' >8-.-2-4 |
      e''4--
    } }  \repeat volta 2 { {
      < c'' e'' >8[-.-1-3 < d''! f''! >8-.] |
      < e'' g'' >8-.-1-3 < e'' g'' >8-. a''16-4( g''16 f''16 e''16) |
      << { d''4->-4 } \\ { b'8-2( g'8) } >> < c'' e'' >8-. < d''! f''! >8-. |
      < e'' g'' >8-. < e'' g'' >8-. a''16-4( g''16 f''16 e''16) |
      < b' d'' >4->---2-4 < a' c'' >8-.-1-3 < b' d'' >8-. |
      < c'' e'' >8-.-1-3 < c'' e'' >8-. f''16-4( e''16 d''16 c''16) |
      << { b'4->-4 } \\ { gis'8-2( e'8) } >> < a' c'' >8-. < b' d'' >8-. |
      < c'' e'' >8-. < c'' e'' >8-. f''16( e''16 d''16 c''16) |
      < gis' b' >4->---2-4
    } {
      b'16( a'16 gis'16 a'16 |
      c''8)-. r8 d''16( c''16 b'16 c''16 |
      e''8)-. r8 f''16( e''16 dis''16 e''16 |
      b''16 a''16 gis''16 a''16 b''16 a''16 gis''16 a''16 |
      c'''8) r8 a''8-.-2 b''8-. |
      c'''8-.-> b''8-. a''8-.-1 gis''8-.-2 a''8-. e''8-. f''8-.-4 d''8-.-2 |
      c''4-- b'8.-2\trill( a'32 b'32 |
      a'4)--
    } }  \key a \major
  \repeat volta 2 { \absolute {
      < a'' a' >8-. < b'' b' >8-. |
      < cis''' cis'' >4->-- < a'' a' >8-. < b'' b' >8-. < cis''' cis'' >8-.-> < b'' b' >8-. < a'' a' >8-. < gis'' gis' >8-. |
      < fis'' fis' >8-. < gis'' gis' >8-. < a'' a' >8-. < b'' b' >8-. < gis'' gis' >8-4( < e'' e' >8)-. < a'' a' >8-. < b'' b' >8-. |
      < cis''' cis'' >4->-- < a'' a' >8-. < b'' b' >8-. < cis''' cis'' >8-.-> < b'' b' >8-. < a'' a' >8-. < gis'' gis' >8-. |
      < fis'' fis' >8-. < b'' b' >8-. < gis'' gis' >8-. < e'' e' >8-. |
      < a'' a' >4--
    } }  \repeat volta 2 { \absolute {
      cis'''16-3( d'''16 cis'''16 b''16 a''16 b''16 a''16 gis''16-3 fis''16 a''16 gis''16 fis''16 |
      eis''16 fis''16 gis''16 eis''16 cis''16-2 dis''16 eis''16 cis''16 |
      fis''16-4 eis''16-1 fis''16 gis''16 a''16 gis''16 a''16-1 b''16 |
      cis'''16 bis''16 cis'''16 bis''16 cis'''16 d'''16 cis'''16 b''16) |
      a''16( b''16 a''16 gis''16-3 fis''16 a''16 gis''16 fis''16 |
      e''!16 fis''16 gis''16 e''16 cis''16-2 dis''16 e''16 cis''16 |
      dis''16-3 e''16 fis''16 dis''16 bis'16-1 cis''16 dis''16 bis'16 |
      cis''4--)
    } }  \repeat volta 2 { \absolute {
      e''16-5( d''!16 cis''16 b'!16 |
      a'16 b'16 cis''16 d''16-1 e''16 fis''16 gis''16 a''16) |
      a''16->-4( gis''16 fis''16 e''16) e''16-5( d''16 cis''16 b'16 |
      a'16-1 b'16 cis''16 d''16-1 e''16 fis''16 gis''16 a''16) |
      ais''8->-3( b''8-.-4) e''16-5( d''16 cis''16 b'16 |
      a'16 b'16 cis''16 d''16-1 e''16 fis''16 gis''16 a''16) |
      a''16->-4( gis''16 fis''16 e''16) e''16-4( d''16 cis''16 b'16 |
      cis''16-3 e''16 a'16-1 cis''16-4 b'16 d''16 gis'16-2 b'16-4 |
      a'4)-- cis'''16( d'''16 cis'''16 b''16 a''16 b''16 a''16 gis''16 fis''16 a''16 gis''16 fis''16 |
      eis''16 fis''16 gis''16 eis''16 cis''16 dis''16 eis''16 cis''16) |
      fis''16( eis''16 fis''16 gis''16 a''16 gis''16 a''16 b''16 |
      cis'''16-3 bis''16 cis'''16 bis''16 cis'''16 bis''16 cis'''16 ais''16-2 |
      d'''16)-4( cis'''16 d'''16 cis'''16 d'''16 cis'''16 d'''16 cis'''16 |
      d'''16 cis'''16 b''16 a''16 gis''16-2 a''16 b''16 gis''16 |
      a''16 b''16 cis'''16 fis''16-2 eis''16 fis''16 gis''16 eis''16 fis''4)--
    } }  \repeat volta 2 { \absolute {
      < a'' a' >8-. < b'' b' >8-. |
      < cis''' cis'' >4->-- < a'' a' >8-. < b'' b' >8-. < cis''' cis'' >8-.-> < b'' b' >8-. < a'' a' >8-. < gis'' gis' >8-. |
      < fis'' fis' >8-. < gis'' gis' >8-. < a'' a' >8-. < b'' b' >8-. < gis'' gis' >8-4( < e'' e' >8)-. < a'' a' >8-. < b'' b' >8-. |
      < cis''' cis'' >4->-- < a'' a' >8-. < b'' b' >8-. < cis''' cis'' >8-.-> < b'' b' >8-. < a'' a' >8-. < gis'' gis' >8-. |
      < fis'' fis' >8-. < b'' b' >8-. < gis'' gis' >8-. < e'' e' >8-. |
      < a'' a' >4--
    } }  \key a \minor
  \repeat volta 2 { {
      b'16-4( a'16 gis'16 a'16-1 |
      c''8)-.-3 r8 d''16-3( c''16 b'16 c''16 |
      e''8)-.-4 r8 f''16-4( e''16 dis''16 e''16-1 |
      b''16-4 a''16 gis''16 a''16 b''16 a''16 gis''16 a''16 |
      c'''4)-> a''8-.-2 c'''8-.-4 |
      \grace { g''!32[( a''32)] } b''8-.-> < fis'' a'' >8-.-2-4 < e'' g'' >8-. < fis'' a'' >8-. |
      \grace { g''32[( a''32)] } b''8-.-> < fis'' a'' >8-.-2-4 < e'' g'' >8-. < fis'' a'' >8-. |
      \grace { g''32[( a''32)] } b''8-.-> < fis'' a'' >8-.-4 < e'' g'' >8-. < dis'' fis'' >8-.-2-4 |
      e''4--
    } }  \repeat volta 2 { {
      < c'' e'' >8[-.-1-3 < d''! f''! >8-.] |
      < e'' g'' >8-.-1-3 < e'' g'' >8-. a''16-4( g''16 f''16 e''16) |
      << { d''4->-4 } \\ { b'8-2( g'8) } >> < c'' e'' >8-. < d''! f''! >8-. |
      < e'' g'' >8-. < e'' g'' >8-. a''16-4( g''16 f''16 e''16) |
      < b' d'' >4->---2-4 < a' c'' >8-.-1-3 < b' d'' >8-. |
      < c'' e'' >8-.-1-3 < c'' e'' >8-. f''16-4( e''16 d''16 c''16) |
      << { b'4->-4 } \\ { gis'8-2( e'8) } >> < a' c'' >8-. < b' d'' >8-. |
      < c'' e'' >8-. < c'' e'' >8-. f''16( e''16 d''16 c''16) |
      < gis' b' >4->---2-4
    } {
      b'16( a'16 gis'16 a'16 |
      c''8)-. r8 d''16( c''16 b'16 c''16 |
      e''8)-. r8 f''16( e''16 dis''16 e''16 |
      b''16 a''16 gis''16 a''16 b''16 a''16 gis''16 a''16 |
      c'''8) r8 a''8-.-2 b''8-. |
      c'''8-.-> b''8-. a''8-.-1 gis''8-.-2 a''8-. e''8-. f''8-.-4 d''8-.-2 |
      c''4-- b'8.-2\trill( a'32 b'32 |
      a'4)--
    } }  \key a \major
  a'16( a''16 b'16 b''16 |
  cis''16-> cis'''16) r8 a'16( a''16 b'16 b''16 | cis''16 cis'''16 b'16 b''16 a'16 a''16 gis'16 gis''16) |
  fis'16( fis''16 gis'16 gis''16 a'16 a''16 b'16 b''16 | gis'16 gis''16 e'16 e''16) a'16( a''16 b'16 b''16 |
  cis''16-> cis'''16) r8 a'16( a''16 b'16 b''16 | cis''16 cis'''16 b'16 b''16 a'16 a''16 gis'16 gis''16) |
  fis'16( fis''16 b'16 b''16 gis'16 gis''16 e'16 e''16) |
  < a' a'' >4 a'16( a''16 b'16 b''16 |
  cis''16-> cis'''16) r8 a'16( a''16 b'16 b''16 | cis''16 cis'''16 b'16 b''16 a'16 a''16 gis'16 gis''16) |
  fis'16( fis''16 gis'16 gis''16 a'16 a''16 b'16 b''16 | gis'16 gis''16 e'16 e''16) a'16( a''16 b'16 b''16 |
  cis''16-> cis'''16) r8 a'16( a''16 b'16 b''16 | cis''16 cis'''16 b'16 b''16 a'16 a''16 gis'16 gis''16) |
  fis'16( fis''16 b'16 b''16 gis'16 gis''16 e'16 e''16) |
  < a' a'' >4-- << { cis'''8. cis'''16 } \\ { cis''4 } >> |
 {
    << { cis'''2-> } \\ { < cis'' e'' a'' >4 r4 } >> |
    << { cis'''2-> } \\ { < cis'' e'' a'' >4 r4 } >> |
    d'''16-4( cis'''16)-. b''16-. cis'''16-. d'''16( cis'''16)-. b''16-. cis'''16 |
    < d''' a'' fis'' >2-> |
    \repeat unfold 4 { \grace d'''8( < cis''' a'' e'' >8)-. }  |
    << { b''4.-3( e'''8)-. } \\ { < gis'' e'' >2 } >> |
    << { cis'''2-> } \\ { < cis'' e'' a'' >4 r4 } >> |
    << { cis'''2-> } \\ { < cis'' e'' a'' >4 r4 } >> |
    d'''16( cis'''16)-. b''16-. cis'''16-. d'''16( cis'''16)-. b''16-. cis'''16 |
    < d''' a'' fis'' >2-> |
    \grace d'''8( < cis''' a'' e'' >2)-. |
    \repeat unfold 4 { \grace cis'''8( < b'' gis'' e'' >8)-. }  |
    a''4-- \grace { e''32[( a''32)] } cis'''8.-.-4 cis'''16 |
    \repeat unfold 2 { \grace { e''32[( a''32)] } cis'''2-> }  |
    d'''16( cis'''16)-. b''16-. cis'''16-. d'''16( cis'''16)-. b''16-. cis'''16 |
    d'''2-> |
    \repeat unfold 4 { \grace { d'''8( } cis'''8)-. }  |
    b''4.-2( e'''8)-. |
    << { cis'''2-> } \\ { < cis'' e'' a'' >4 r4 } >> |
    << { cis'''2-> } \\ { < cis'' e'' a'' >4 r4 } >> |
    d'''16( cis'''16)-. b''16-. cis'''16-. d'''16( cis'''16)-. b''16-. cis'''16 |
    < d''' a'' fis'' >2-> |
    \grace { d'''8( } < cis''' a'' e'' >2)-. |
    \repeat unfold 4 { \grace { cis'''8( } < b'' gis'' e'' >8)-. }  |
    < a' cis'' e'' a''-- >4. < cis'' cis''' >8-. |
    < a' a''-- >4. < e'' e''' >8-. |
    < a' a''-- >4. < cis'' cis''' >8-. |
    < a' a'' >8-. < cis'' cis''' >8-. < a' a'' >8-. < e'' e''' >8-. |
    < a' a'' >4-. < a' cis'' e'' a'' >4-.( |
    < a' cis'' e'' a'' >4)-. r4
  } \bar "|."
 
}

lower = {
  \clef "bass"
  \key a \minor
  \time 2/4
  \partial 4 \repeat volta 2 { {
      r4 |
      a8(-5 < c' e' >8)-. < c' e' >8-. < c' e' >8-. |
      a8( < c' e' >8)-. < c' e' >8-. < c' e' >8-. |
      a8-. < c' e' >8-. a8-. < c' e' >8-. |
      a8( < c' e' >8)-. < c' e' >8-. < c' e' >8-. |
      e8-.-> < b e' >8-. < b e' >8-. < b e' >8-. |
      e8-.-> < b e' >8-. < b e' >8-. < b e' >8-. |
      e8-.-> < b e' >8-. b,8-. b8-. |
      e4--
    } }  \repeat volta 2 { { \repeat unfold 2 {
        r4 |
        c8-. c'8-. e8-. e'8-. |
        g4
      }  \repeat unfold 2 {
        r4 |
        a,8-. a8-. c8-. c'8-. |
        e4
      }  } {
      r4 |
      a8( < c' e' >8)-. < c' e' >8-. < c' e' >8-. |
      a8( < c' e' >8)-. < c' e' >8-. < c' e' >8-. |
      a8-. < c' e' >8-. a8-. < c' e' >8-. |
      f8( < a dis' >8)-. < a dis' >8-. < a dis' >8-. |
      e8-. < a e' >8-. d!8-. < f b >8-. |
      c8-. < e a >8-. d8-. < f b >8-. |
      < e a >8-.-4-1 < e a >8-. < e gis >8-.-4-2 < e gis >8-. |
      < a, a >4--
    } }  \key a \major
  \repeat volta 2 { {
      r4 { { \grace { a,32[( cis32 e32)] } a8-.-> a8-. } a8-. a8-. } { { \grace { a,32[( cis32 e32)] } a8-.-> a8-. } a8-. a8-. } { \grace { d,32[( fis,32 a,32)] } d8-.-> d8-. } { \grace { dis,32[( fis,32 a,32)] } dis8-.-> dis8-. } { { \grace { e,32[( gis,32 b,32)] } e8-.-> e8-. } e8-. e8-. } { { \grace { a,32[( cis32 e32)] } a8-.-> a8-. } a8-. a8-. } { { \grace { a,32[( cis32 e32)] } a8-.-> a8-. } a8-. a8-. } { \grace { d,32[( fis,32 a,32)] } d8-.-> d8-. } { \grace { e,32[( gis,32 b,32)] } e8-.-> e8-. }
    } a,4^- }  \repeat volta 2 { \absolute {
      r4 |
      fis8-5( < a cis' >8)-. < a cis' >8-. < a cis' >8-. |
      gis8-4( < b cis' >8)-. < b cis' >8-. < b cis' >8-. |
      fis8( < a cis' >8)-. < a cis' >8-. < a cis' >8-. |
      eis8( < gis cis' >8)-. < gis cis' >8-. < gis cis' >8-. |
      fis8( < a cis' >8)-. < a cis' >8-. < a cis' >8-. |
      gis8( < cis' e'! >8)-. < cis' e' >8-. < cis' e' >8-. |
      gis8( < dis' fis' >8)-. < dis' fis' >8-. < dis' fis' >8-. |
      < cis' e' >4--
    } }  \repeat volta 2 { \absolute {
      r4 |
      a8( < cis' e' >8)-. < cis' e' >8-. < cis' e' >8-. |
      b8-. < d' e' >8-. gis8-. < d' e' >8-. |
      a8( < cis' e' >8)-. < cis' e' >8-. < cis' e' >8-. |
      e8( < gis d' >8)-. < gis d' >8-. < gis d' >8-. |
      a8( < cis' e' >8)-. < cis' e' >8-. < cis' e' >8-. |
      b8-. < d' e' >8-. gis8-. < d' e' >8-. |
      a8-.-1 fis8-.-2 d8-. e8-. a,8-. a8-. r4 |
      fis8( < a cis' >8)-. < a cis' >8-. < a cis' >8-. |
      gis8( < b cis' >8)-. < b cis' >8-. < b cis' >8-. |
      fis8( < a cis' >8)-. < a cis' >8-. < a cis' >8-. |
      cis8( < gis cis' >8)-. < g cis' >8-. < fis cis' >8-. |
      b,8( < fis b >8)-. < fis b >8-. < fis b >8-. |
      b,8( < gis! b >8)-. < gis b >8-. < gis b >8-. |
      cis8-. < fis a >8-. cis8-. < gis b >8-. < fis a >4--
    } }  \repeat volta 2 { {
      r4 { { \grace { a,32[( cis32 e32)] } a8-.-> a8-. } a8-. a8-. } { { \grace { a,32[( cis32 e32)] } a8-.-> a8-. } a8-. a8-. } { \grace { d,32[( fis,32 a,32)] } d8-.-> d8-. } { \grace { dis,32[( fis,32 a,32)] } dis8-.-> dis8-. } { { \grace { e,32[( gis,32 b,32)] } e8-.-> e8-. } e8-. e8-. } { { \grace { a,32[( cis32 e32)] } a8-.-> a8-. } a8-. a8-. } { { \grace { a,32[( cis32 e32)] } a8-.-> a8-. } a8-. a8-. } { \grace { d,32[( fis,32 a,32)] } d8-.-> d8-. } { \grace { e,32[( gis,32 b,32)] } e8-.-> e8-. }
    } a,4^- }  \key a \minor
  \repeat volta 2 { {
      r4 |
      a8(-5 < c' e' >8)-. < c' e' >8-. < c' e' >8-. |
      a8( < c' e' >8)-. < c' e' >8-. < c' e' >8-. |
      a8-. < c' e' >8-. a8-. < c' e' >8-. |
      a8( < c' e' >8)-. < c' e' >8-. < c' e' >8-. |
      e8-.-> < b e' >8-. < b e' >8-. < b e' >8-. |
      e8-.-> < b e' >8-. < b e' >8-. < b e' >8-. |
      e8-.-> < b e' >8-. b,8-. b8-. |
      e4--
    } }  \repeat volta 2 { { \repeat unfold 2 {
        r4 |
        c8-. c'8-. e8-. e'8-. |
        g4
      }  \repeat unfold 2 {
        r4 |
        a,8-. a8-. c8-. c'8-. |
        e4
      }  } {
      r4 |
      a8( < c' e' >8)-. < c' e' >8-. < c' e' >8-. |
      a8( < c' e' >8)-. < c' e' >8-. < c' e' >8-. |
      a8-. < c' e' >8-. a8-. < c' e' >8-. |
      f8( < a dis' >8)-. < a dis' >8-. < a dis' >8-. |
      e8-. < a e' >8-. d!8-. < f b >8-. |
      c8-. < e a >8-. d8-. < f b >8-. |
      < e a >8-.-4-1 < e a >8-. < e gis >8-.-4-2 < e gis >8-. |
      < a, a >4--
    } }  \key a \major
  r4 |
  \grace { a,32[( cis32 e32)] } a8-.-> a8-. a8-. a8-. |
  \grace { a,32[( cis32 e32)] } a8-.-> a8-. a8-. a8-. |
  \grace { d,32[( fis,32 a,32)] } d8-.-> d8-. \grace { dis,32[( fis,32 a,32)] } dis8-.-> dis8-. |
  \grace { e,32[( gis,32 b,32)] } e8-.-> e8-. e8-. e8-. |
  \grace { a,32[( cis32 e32)] } a8-.-> a8-. a8-. a8-. |
  \grace { a,32[( cis32 e32)] } a8-.-> a8-. a8-. a8-. |
  \grace { d,32[( fis,32 a,32)] } d8-.-> d8-. \grace { e,32[( gis,32 b,32)] } e8-.-> e8-. |
  a,4 r4 |
  \grace { a,32[( cis32 e32)] } a8-.-> a8-. a8-. a8-. |
  \grace { a,32[( cis32 e32)] } a8-.-> a8-. a8-. a8-. |
  \grace { d,32[( fis,32 a,32)] } d8-.-> d8-. \grace { dis,32[( fis,32 a,32)] } dis8-.-> dis8-. |
  \grace { e,32[( gis,32 b,32)] } e8-.-> e8-. e8-. e8-. |
  \grace { a,32[( cis32 e32)] } a8-.-> a8-. a8-. a8-. |
  \grace { a,32[( cis32 e32)] } a8-.-> a8-. a8-. a8-. |
  \grace { d,32[( fis,32 a,32)] } d8-.-> d8-. \grace { e,32[( gis,32 b,32)] } e8-.-> e8-. |
  \grace { a,32[( cis32 e32)] } a8-.-> a8-. a8-. a8-. | {
    { { \grace { a,32[( cis32 e32)] } a8-.-> a8-. } a8-. a8-. } { { \grace { a,32[( cis32 e32)] } a8-.-> a8-. } a8-. a8-. } { { \grace { a,32[( cis32 e32)] } a8-.-> a8-. } a8-. a8-. } { { \grace { d,32[( fis,32 a,32)] } d8-.-> d8-. } d8-. d8-. } { { \grace { a,32[( cis32 e32)] } a8-.-> a8-. } a8-. a8-. } { { \grace { e,32[( gis,32 b,32)] } e8-.-> e8-. } e8-. e8-. } { { \grace { a,32[( cis32 e32)] } a8-.-> a8-. } a8-. a8-. } { { \grace { a,32[( cis32 e32)] } a8-.-> a8-. } a8-. a8-. } { { \grace { a,32[( cis32 e32)] } a8-.-> a8-. } a8-. a8-. } { { \grace { d,32[( fis,32 a,32)] } d8-.-> d8-. } d8-. d8-. } { { \grace { a,32[( cis32 e32)] } a8-.-> a8-. } a8-. a8-. } { { \grace { e,32[( gis,32 b,32)] } e8-.-> e8-. } e8-. e8-. } a16( e'16 cis'16 e'16 a16 e'16 cis'16 e'16) \repeat unfold 6 { a16 e'16 cis'16 e'16 }  \repeat unfold 2 { a16 fis'16 d'16 fis'16 }  \repeat unfold 2 { a16 e'16 cis'16 e'16 }  \repeat unfold 2 { e16 e'16 gis16 e'16 }  { { \grace { a,32[( cis32 e32)] } a8-.-> a8-. } a8-. a8-. } { { \grace { a,32[( cis32 e32)] } a8-.-> a8-. } a8-. a8-. } { { \grace { a,32[( cis32 e32)] } a8-.-> a8-. } a8-. a8-. } { { \grace { d,32[( fis,32 a,32)] } d8-.-> d8-. } d8-. d8-. } { { \grace { a,32[( cis32 e32)] } a8-.-> a8-. } a8-. a8-. } { { \grace { e,32[( gis,32 b,32)] } e8-.-> e8-. } e8-. e8-. } { { \grace { a,32[( cis32 e32)] } a8-.-> a8-. } a8-. a8-. } { { \grace { a,32[( cis32 e32)] } a8-.-> a8-. } a8-. a8-. } { { \grace { a,32[( cis32 e32)] } a8-.-> a8-. } a8-. a8-. } { \grace { a,32[( cis32 e32)] } a8-.-> a8-. } { \grace { a,32[( cis32 e32)] } a8-.-> a8-. } a,4-. < a, cis e a >4-.( < a, cis e a >4)-. r4
  } \bar "|."
 
}

\score {
  \new PianoStaff <<
    \new Staff = "upper" \upper
    \new Staff = "lower" \lower
  >>
  \layout { }
}

\score {
  \unfoldRepeats
  \new PianoStaff <<
    \new Staff = "upper" \upper
    \new Staff = "lower" \lower
  >>
  \midi { \tempo 4 = 120 }
}
