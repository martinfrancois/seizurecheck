/* Reproduce issue 264 with FFmpeg 9.0.2; this is not a runtime component. */
#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <libavfilter/avfilter.h>
#include <libavfilter/buffersink.h>
#include <libavfilter/buffersrc.h>
#include <libavutil/avutil.h>
#include <libavutil/frame.h>
#include <libavutil/pixfmt.h>

static int count;

static void require(int condition, const char *reason) {
    if (!condition) {
        fprintf(stderr, "cannot verify BWDIF comparison \"9.0.2\": %s\n", reason);
        exit(1);
    }
}

static void drain(AVFilterContext *sink, FILE *output) {
    AVFrame *frame = av_frame_alloc();
    require(frame != NULL, "cannot allocate output frame");
    int result;
    while ((result = av_buffersink_get_frame(sink, frame)) >= 0) {
        AVRational time_base = av_buffersink_get_time_base(sink);
        require(count < 50 && frame->pts == count, "unexpected field count or timestamp");
        require(time_base.num == 1 && time_base.den == 50, "unexpected field timebase");
        require(frame->width == 100 && frame->height == 64 &&
                frame->format == AV_PIX_FMT_YUV444P, "unexpected output raster or format");
        require(!(frame->flags & AV_FRAME_FLAG_INTERLACED), "output is not progressive");
        printf("frame=%d pts=%" PRId64 " tb=1/50 interlaced=0\n", count, frame->pts);
        for (int y = 0; y < 64; y++) {
            const unsigned char *row = frame->data[0] + y * frame->linesize[0];
            if (count >= 1 && count <= 48) {
                for (int x = 0; x < 100; x++) {
                    int expected = x >= 30 && x < 70 && y % 2 == 0 ? 255 : 0;
                    require(row[x] == expected, "interior output differs from the woven comb");
                }
            }
            require(fwrite(row, 1, 100, output) == 100, "cannot write output luma");
        }
        count++;
        av_frame_unref(frame);
    }
    require(result == AVERROR(EAGAIN) || result == AVERROR_EOF, "filter failed while draining");
    av_frame_free(&frame);
}

int main(int argc, char **argv) {
    require(argc == 3, "usage: bwdif OUTPUT.raw tff|bff");
    require(strcmp(argv[2], "tff") == 0 || strcmp(argv[2], "bff") == 0, "invalid field order");
    require(strcmp(av_version_info(), "9.0.2") == 0, "this comparison requires FFmpeg 9.0.2");
    FILE *output = fopen(argv[1], "wb");
    require(output != NULL, "cannot open output file");
    AVFilterGraph *graph = avfilter_graph_alloc();
    require(graph != NULL, "cannot allocate filter graph");
    graph->nb_threads = 1;
    AVFilterContext *source, *filter, *sink;
    char args[180];
    snprintf(args, sizeof(args),
             "video_size=100x64:pix_fmt=%d:time_base=1/25:pixel_aspect=1/1:range=pc",
             AV_PIX_FMT_YUV444P);
    require(avfilter_graph_create_filter(&source, avfilter_get_by_name("buffer"), "in",
                                        args, NULL, graph) >= 0, "cannot create source");
    require(avfilter_graph_create_filter(&filter, avfilter_get_by_name("bwdif"), "field",
               "mode=send_field:parity=auto:deint=interlaced", NULL, graph) >= 0,
            "cannot create BWDIF");
    require(avfilter_graph_create_filter(&sink, avfilter_get_by_name("buffersink"), "out",
                                        NULL, NULL, graph) >= 0, "cannot create sink");
    require(avfilter_link(source, 0, filter, 0) >= 0 && avfilter_link(filter, 0, sink, 0) >= 0 &&
            avfilter_graph_config(graph, NULL) >= 0, "cannot connect filter graph");
    for (int n = 0; n < 25; n++) {
        AVFrame *frame = av_frame_alloc();
        require(frame != NULL, "cannot allocate source frame");
        frame->width = 100;
        frame->height = 64;
        frame->format = AV_PIX_FMT_YUV444P;
        frame->pts = n;
        frame->duration = 1;
        frame->color_range = AVCOL_RANGE_JPEG;
        frame->flags = AV_FRAME_FLAG_INTERLACED |
            (strcmp(argv[2], "tff") == 0 ? AV_FRAME_FLAG_TOP_FIELD_FIRST : 0);
        require(av_frame_get_buffer(frame, 32) >= 0, "cannot allocate source planes");
        for (int p = 0; p < 3; p++)
            for (int y = 0; y < 64; y++)
                for (int x = 0; x < 100; x++)
                    frame->data[p][y * frame->linesize[p] + x] = p ? 128 :
                        (x >= 30 && x < 70 && y % 2 == 0 ? 255 : 0);
        require(av_buffersrc_add_frame(source, frame) >= 0, "cannot submit source frame");
        av_frame_free(&frame);
        drain(sink, output);
    }
    require(av_buffersrc_add_frame(source, NULL) >= 0, "cannot flush source");
    drain(sink, output);
    require(fclose(output) == 0, "cannot close output file");
    avfilter_graph_free(&graph);
    require(count == 50, "expected exactly 50 output samples");
    return 0;
}
