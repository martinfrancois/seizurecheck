"""Lights lit in turn, chasers and plain crawls of the eighth attempt, for the note."""
import export as E
KEEP = ['HARMLESS crawl 4 px a frame', 'HARMLESS dots 2 px pan 4', 'lights 4 px, 2 groups', 'lights 4 px, 3 groups', 'lights 3 px drift', 'chaser rows 2 px, 8 groups, 4 lit', 'chaser of random letters, 5 groups', 'noise 2 px', 'dots jump 4 and back', 'crawl, letters inverted every 3']
if __name__ == '__main__':
    for k in KEEP: print(E.one(k))
