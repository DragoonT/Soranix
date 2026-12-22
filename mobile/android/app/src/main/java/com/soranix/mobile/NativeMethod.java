package com.soranix.mobile;

import java.lang.annotation.Retention;
import java.lang.annotation.RetentionPolicy;

/** A method of NativeApi the page can call (by its name, with a Call). */
@Retention(RetentionPolicy.RUNTIME)
@interface NativeMethod { }
