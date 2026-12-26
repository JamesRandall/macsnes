; Flying: mode 7, which is one flat picture turned and stretched. Turn and
; stretch it differently on every line, and it's the ground.
;
; Left and right steer, B goes, Y stops, L and R steer harder.

        title "FLYING"
        include "lib/start.inc"
        include "lib/sound.inc"

HORIZON = 64                    ; the first line of ground
LINES = 224-HORIZON
PIVOT = 184                     ; the line the ship's on: it's what the world turns about

Angle = $20                     ; 256 to a circle, and a fraction below
PosX = $22                         ; where it is: a fraction, then pixels
PosY = $25
Speed = $28
Cos = $2A
Sin = $2C
CosSign = $2E
SinSign = $30
Which = $32                     ; the tables being shown: 0 or $1000
Next = $34
Temp = $36
Lean = $38
Top = $3A

Along = $0600                   ; how much of each there is on each line
Across = $0800
Tables = $7E4000                ; $7E4000 and $7E5000: AB, and $800 on, CD
World7F = $7F0000
Table = $4000                   ; (without its bank)

Main:   lda #$62                ; sprites 16 and 32, from $4000
        sta OBSEL
        stz M7SEL
        lda #$50                ; words at $5000, their letters at $6000
        sta BG3SC
        lda #$06
        sta BG34NBA

        ; The ground's characters are every other byte...
        ldx #0
        stx VMADDL
        lda #$80
        sta VMAIN
        ldx #Ground
        stx A1T0L
        stz A1B0
        ldx #$1900
        stx DMAP0
        ldx #GroundEnd-Ground
        stx DAS0L
        lda #1
        sta MDMAEN
        ; ...and its map's the rest of them.
        jsr Unpack
        stz VMAIN
        ldx #0
        stx VMADDL
        ldx #$1800
        stx DMAP0
        ldx #0
        stx A1T0L
        lda #$7F
        sta A1B0
        ldx #$4000
        stx DAS0L
        lda #1
        sta MDMAEN
        lda #$80
        sta VMAIN

        ldx #$6000
        stx VMADDL
        ldx #Font
        ldy #FontEnd-Font
        jsr Copy
        ldx #Ship
        ldy #$4000
.ship:  sty VMADDL
        phx
        phy
        ldy #128
        jsr Copy
        rep #$20
        pla
        clc
        adc #$100
        tay
        pla
        clc
        adc #128
        tax
        sep #$20
        cpy #$4400
        bne .ship

        lda #0
        ldx #Palette
        ldy #PaletteEnd-Palette
        jsr Colours
        lda #128
        ldx #ShipColours
        ldy #32
        jsr Colours
        ldx #$5000              ; an empty map
        stx VMADDL
        ldx #0
        ldy #$400
.empty: stx VMDATAL
        dey
        bne .empty
        lda #$34
        sta Style
        ldx #$5000+2*32+2
        stx VMADDL
        ldx #Words
        jsr Print
        ldx #$5000+4*32+2
        stx VMADDL
        ldx #Units
        jsr Print

        ; Off we go, on the road.
        ldx #64*8
        stx PosY+1
        ldx #884
        stx PosX+1
        stz PosX
        stz PosY

        ldx #$1B03              ; two registers, twice each: A and B
        stx DMAP1
        lda #$7E
        sta A1B1
        ldx #$1D03              ; C and D
        stx DMAP2
        sta A1B2
        ldx #$0500              ; the mode
        stx DMAP3
        ldx #Modes
        stx A1T3L
        stz A1B3
        ldx #$2C00              ; what's on
        stx DMAP4
        ldx #Layers
        stx A1T4L
        stz A1B4
        ldx #$2103              ; the sky: which colour, and what it is
        stx DMAP5
        ldx #Sky
        stx A1T5L
        stz A1B5
        jsr Aim
        jsr Tilt
        jsr Begin
        lda #$3E
        sta HDMAEN

.loop:  jsr Steer
        jsr Move
        jsr Aim
        jsr Tilt
        jsr Ship32
        jsr Wait
        bra .loop

; World, from how many of what, to memory: so there's a copy to look at.
Unpack: ldx #0
        ldy #0
.run:   lda World,y
        beq .end
        sta Temp
        iny
        lda World,y
        iny
.same:  sta.l World7F,x
        inx
        dec Temp
        bne .same
        bra .run
.end:   rts

Steer:  stz Lean
        ldx #$0140
        lda Pad                 ; L and R
        and #$30
        beq .slow
        ldx #$0280
.slow:  stx Temp
        lda Pad+1
        bit #PAD_LEFT>>8
        beq .right
        rep #$20
        lda Angle
        sec
        sbc Temp
        sta Angle
        sep #$20
        lda #$FC
        sta Lean
        bra .go
.right: bit #PAD_RIGHT>>8
        beq .go
        rep #$20
        lda Angle
        clc
        adc Temp
        sta Angle
        sep #$20
        lda #4
        sta Lean
.go:    jsr Under               ; the road's quicker than the grass, and the grass than the water
        tax
        lda Fastest,x
        sta Top
        lda Pad+1
        bmi .faster             ; (B's the top bit)
        bit #PAD_Y>>8
        beq .coast
        lda Speed
        sec
        sbc #4
        bcs .set
        lda #0
        bra .set
.coast: lda Speed
        beq .done
        dec a
        bra .set
.faster: lda Speed
        cmp Top
        bcs .over
        inc a
        inc a
        bra .set
.over:  sec
        sbc #3
.set:   sta Speed
.done:  rts

; What it's over.
Under:  rep #$20
        lda PosY+1                 ; / 8, x 128
        and #$03F8
        asl a
        asl a
        asl a
        asl a
        sta Temp
        lda PosX+1
        and #$03F8
        lsr a
        lsr a
        lsr a
        ora Temp
        tax
        lda #0
        sep #$20
        lda.l World7F,x
        rts

; The angle's sine and cosine: how big, and which way.
Aim:    lda Angle+1
        jsr Turned
        sty Sin
        stx SinSign
        lda Angle+1
        clc
        adc #64
        jsr Turned
        sty Cos
        stx CosSign
        rts
; A's sine: Y how big, 0 to 255; X $FFFF if it's below nothing.
Turned: rep #$20
        and #$FF
        asl a
        tax
        lda Sines,x
        ldx #0
        bpl .up
        eor #$FFFF
        inc a
        dex
.up:    tay
        sep #$20
        rts

; Forwards is up the map.
Move:   lda Speed
        sta WRMPYA
        lda Sin
        sta WRMPYB
        ldx SinSign
        stx Temp
        jsr .share
        clc
        adc PosX
        sta PosX
        sep #$20
        lda PosX+2
        adc Temp
        and #3                  ; it goes round and round
        sta PosX+2
        lda Speed
        sta WRMPYA
        lda Cos
        sta WRMPYB
        rep #$20
        lda CosSign
        eor #$FFFF
        sta Temp
        jsr .share
        clc
        adc PosY
        sta PosY
        sep #$20
        lda PosY+2
        adc Temp
        and #3
        sta PosY+2
        rts
; A 64th of what was multiplied, with a sign.
.share: rep #$20
        nop
        lda RDMPYL
        lsr a
        lsr a
        lsr a
        lsr a
        lsr a
        lsr a
        bne .some
        stz Temp                ; (Nothing hasn't a sign.)
.some:  eor Temp
        sec
        sbc Temp
        rts
        a8

; Works out the ground, a line at a time. What's further off is smaller; and it's all turned.
Tilt:   lda Cos
        ldx #Along
        jsr Shares
        lda Sin
        ldx #Across
        jsr Shares
        rep #$20
        lda Which
        eor #$1000
        sta Next
        tax
        sep #$20
        lda #HORIZON            ; nothing to do until the ground starts
        sta.l Tables,x
        sta.l Tables+$800,x
        lda #$80|127            ; then lines one after another
        sta.l Tables+5,x
        sta.l Tables+$805,x
        lda #$80|(LINES-127)
        sta.l Tables+6+127*4,x
        sta.l Tables+$806+127*4,x
        lda #0
        sta.l Tables+7+LINES*4,x
        sta.l Tables+$807+LINES*4,x
        rep #$20
        phb
        pea $7E7E
        plb
        plb
        inx
        ldy #0
        lda #1
        jsr .lines              ; (the four bytes before the ground, which don't matter)
        inx
        ldy #0
        lda #127
        jsr .lines
        inx
        ldy #127*2
        lda #LINES-127
        jsr .lines
        plb
        sep #$20
        rts
        a16
.lines: sta Temp
.line:  lda Along,y
        eor CosSign
        sec
        sbc CosSign
        sta Table,x      ; A
        sta Table+$802,x ; and D
        lda Across,y
        eor SinSign
        sec
        sbc SinSign
        sta Table+$800,x ; C
        eor #$FFFF
        inc a
        sta Table+2,x    ; and B, the other way
        inx
        inx
        inx
        inx
        iny
        iny
        dec Temp
        bne .line
        rts
        a8

; A (of 256) of each line's scale, to X.
Shares: sta WRMPYA
        ldy #0
.each:  lda Scale,y
        sta WRMPYB
        iny
        nop
        nop
        nop
        lda RDMPYH
        sta Temp
        lda Scale,y
        sta WRMPYB
        iny
        nop
        nop
        clc
        lda RDMPYL
        adc Temp
        sta $0000,x
        lda RDMPYH
        adc #0
        sta $0001,x
        inx
        inx
        cpy #LINES*2
        bne .each
        rts

Ship32: lda #112
        clc
        adc Lean
        sta Sprites
        lda Frame               ; it isn't quite still
        lsr a
        lsr a
        lsr a
        and #1
        clc
        adc #150
        sta Sprites+1
        stz Sprites+2
        lda #$20
        sta Sprites+3
        lda #2
        sta Sprites+512
        rts

Blank:  rep #$20                ; the new tables
        lda Next
        sta Which
        clc
        adc #Table
        sta A1T1L
        clc
        adc #$800
        sta A1T2L
        sep #$20
        lda PosX+1                 ; what it all turns about
        sta M7X
        lda PosX+2
        sta M7X
        lda PosY+1
        sta M7Y
        lda PosY+2
        sta M7Y
        rep #$20
        lda PosX+1
        sec
        sbc #128
        sep #$20
        sta BG1HOFS
        xba
        sta BG1HOFS
        rep #$20
        lda PosY+1
        sec
        sbc #PIVOT
        sep #$20
        sta BG1VOFS
        xba
        sta BG1VOFS
        lda #4                  ; the words don't move
        stz BG3HOFS
        stz BG3HOFS
        stz BG3VOFS
        stz BG3VOFS
        ; How fast
        ldx #$5000+4*32+8
        stx VMADDL
        lda Speed
        ldx #100
        jsr .digit
        ldx #10
        jsr .digit
        ldx #1
.digit: stx Temp
        ldx #0
.count: cmp Temp
        bcc .show
        sbc Temp
        inx
        bra .count
.show:  pha
        txa
        clc
        adc #'0'-32
        sta VMDATAL
        lda Style
        sta VMDATAH
        pla
        rts

Words:  db "B GOES, Y STOPS, ARROWS TURN",0
Units:  db "SPEED",0

; How fast it can go over each sort of ground.
Fastest: db 110, 100, 220, 180, 50, 90, 220, 220, 40, 220, 50, 0,0,0,0,0

Sines:  sinew 256, 255
; What a pixel's worth, on each line: a 256th's 1.
Scale:  tabw LINES, 21504/(i+8)

Modes:  db HORIZON,$09, 1,$07, 0
Layers: db HORIZON,$14, 1,$11, 0
Sky:    db 8,0,0
        rgb $2040A0
        db 8,0,0
        rgb $3058B8
        db 8,0,0
        rgb $4070C8
        db 8,0,0
        rgb $5888D8
        db 8,0,0
        rgb $78A0E8
        db 8,0,0
        rgb $98B8F0
        db 8,0,0
        rgb $B8D0F8
        db 7,0,0
        rgb $D8E8FF
        db 1,0,0
        rgb $D8E8FF
        db 0

Palette: rgb 0, $48A038, $388830, $707078, $808088, $F0F0F0, $E8E8E8, $2860C8, $5090F0, $E0C878, $C8B060, $202020, $206028, 0,0,0
        rgb 0,0,0,0, 0, $FFFFFF, $203060, 0
PaletteEnd:
ShipColours:
        rgb 0, $202038, $D83030, $F0D040, 0, $A0E0FF, $4080C0, $FF9020, $FFF0A0, 0,0,0,0,0,0,0

        include "lib/font.inc"
        include "lib/flying.inc"
