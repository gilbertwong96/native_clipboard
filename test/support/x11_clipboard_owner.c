#include <X11/Xlib.h>
#include <X11/Xatom.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

int main(int argc, char **argv) {
    if (argc != 4) {
        fprintf(stderr, "usage: %s <target> <data-file> <refuse-targets|serve-targets>\n", argv[0]);
        return 2;
    }

    const char *target_name = argv[1];
    const char *data_path = argv[2];
    int refuse_targets = strcmp(argv[3], "refuse-targets") == 0;

    FILE *file = fopen(data_path, "rb");
    if (!file) {
        perror("fopen");
        return 1;
    }
    fseek(file, 0, SEEK_END);
    long length = ftell(file);
    fseek(file, 0, SEEK_SET);
    if (length < 0) {
        fclose(file);
        return 1;
    }
    unsigned char *data = malloc((size_t)length + 1);
    if (!data) {
        fclose(file);
        return 1;
    }
    if (length > 0 && fread(data, 1, (size_t)length, file) != (size_t)length) {
        free(data);
        fclose(file);
        return 1;
    }
    fclose(file);

    Display *display = XOpenDisplay(NULL);
    if (!display) {
        fprintf(stderr, "cannot open display\n");
        free(data);
        return 1;
    }

    Window root = RootWindow(display, DefaultScreen(display));
    Window window = XCreateSimpleWindow(display, root, 0, 0, 1, 1, 0, 0, 0);
    Atom clipboard = XInternAtom(display, "CLIPBOARD", False);
    Atom targets_atom = XInternAtom(display, "TARGETS", False);
    Atom target_atom = XInternAtom(display, target_name, False);

    XSetSelectionOwner(display, clipboard, window, CurrentTime);
    if (XGetSelectionOwner(display, clipboard) != window) {
        fprintf(stderr, "could not acquire CLIPBOARD selection\n");
        XCloseDisplay(display);
        free(data);
        return 1;
    }

    alarm(10);
    printf("READY\n");
    fflush(stdout);

    for (;;) {
        XEvent event;
        XNextEvent(display, &event);
        if (event.type == SelectionClear) {
            break;
        }
        if (event.type != SelectionRequest) {
            continue;
        }

        XSelectionRequestEvent *request = &event.xselectionrequest;
        XSelectionEvent reply;
        memset(&reply, 0, sizeof(reply));
        reply.type = SelectionNotify;
        reply.display = display;
        reply.requestor = request->requestor;
        reply.selection = request->selection;
        reply.target = request->target;
        reply.time = request->time;
        reply.property = None;

        if (request->property == None) {
            XSendEvent(display, request->requestor, False, NoEventMask, (XEvent *)&reply);
            XFlush(display);
            continue;
        }

        if (request->target == targets_atom && !refuse_targets) {
            Atom targets[] = {targets_atom, target_atom};
            XChangeProperty(display, request->requestor, request->property, XA_ATOM, 32,
                            PropModeReplace, (unsigned char *)targets, 2);
            reply.property = request->property;
        } else if (request->target == target_atom) {
            Atom type = strcmp(target_name, "STRING") == 0 ? XA_STRING : target_atom;
            XChangeProperty(display, request->requestor, request->property, type, 8,
                            PropModeReplace, data, (int)length);
            reply.property = request->property;
        }

        XSendEvent(display, request->requestor, False, NoEventMask, (XEvent *)&reply);
        XFlush(display);
    }

    XCloseDisplay(display);
    free(data);
    return 0;
}
